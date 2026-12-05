<script setup lang="ts">
import { computed, onMounted, reactive, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import FieldControl from '../components/FieldControl.vue'
import ApiPanel from '../components/ApiPanel.vue'
import { api, ApiError, type Doc, type FieldDef, type Version } from '../api/client'
import { schema } from '../store'

const route = useRoute()
const router = useRouter()

const slug = computed(() => String(route.params.slug ?? ''))
const id = computed(() => {
  const raw = route.params.id
  return Array.isArray(raw) ? (raw[0] ?? '') : (raw ?? '')
})
const isNew = computed(() => !id.value)
const collection = computed(() =>
  schema.value?.collections.find((item) => item.slug === slug.value) ?? null,
)
const pageSlug = computed(() => String(form.slug ?? ''))

// 当前登录用户，用于判断能不能改这个 auth 用户的密码。
const currentUser = ref<Doc | null>(null)
const isAuthCollection = computed(() => collection.value?.auth === true)
const isSelf = computed(() => Boolean(currentUser.value?.id) && currentUser.value?.id === id.value)
const isAdmin = computed(() =>
  Array.isArray(currentUser.value?.roles) && currentUser.value.roles.includes('admin'),
)
const canChangePassword = computed(
  () => isAuthCollection.value && !isNew.value && (isSelf.value || isAdmin.value),
)
const showPassword = ref(false)
const passwordCurrent = ref('')
const passwordNext = ref('')
const passwordConfirm = ref('')
const passwordSaving = ref(false)
const passwordError = ref('')
const passwordNotice = ref('')

function preview() {
  if (pageSlug.value) window.open(`/site/${pageSlug.value}`, '_blank')
}

// SEO 插件提供的 meta Group 字段：有则显示 SEO Tab。
const seoField = computed<FieldDef | null>(() =>
  collection.value?.fields.find(
    (field) => field.name === 'meta' && field.field_type === 'group',
  ) ?? null,
)
const metaValue = computed<Record<string, unknown>>(() => {
  const value = form.meta
  return value && typeof value === 'object' && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : {}
})
function setMeta(name: string, value: unknown) {
  form.meta = { ...metaValue.value, [name]: value }
}

const SEO_TITLE_MIN = 50
const SEO_TITLE_MAX = 60
const SEO_DESC_MIN = 100
const SEO_DESC_MAX = 150

const seoTitle = computed(() => String(metaValue.value.title ?? ''))
const seoDescription = computed(() => String(metaValue.value.description ?? ''))
const seoTitleOk = computed(() =>
  seoTitle.value.length >= SEO_TITLE_MIN && seoTitle.value.length <= SEO_TITLE_MAX,
)
const seoDescriptionOk = computed(() =>
  seoDescription.value.length >= SEO_DESC_MIN && seoDescription.value.length <= SEO_DESC_MAX,
)
const seoImageOk = computed(() => Boolean(metaValue.value.ogImage))
const seoPassed = computed(
  () => [seoTitleOk.value, seoDescriptionOk.value, seoImageOk.value].filter(Boolean).length,
)

// 站点名从 site-settings global 读取，未配置时 SEO 标题不加后缀。
const siteName = ref('')
onMounted(async () => {
  try {
    currentUser.value = await api.me()
  } catch {
    // 路由守卫会处理未登录
  }
  try {
    const settings = await api.getGlobal('site-settings')
    siteName.value = String(settings.siteName ?? '')
  } catch {
    // 未配置 site-settings 时保持空后缀
  }
})

function generateTitle() {
  const base = String(form.title ?? '').trim()
  if (!base) return
  const suffix = siteName.value ? `丨${siteName.value}` : ''
  setMeta('title', `${base}${suffix}`.slice(0, SEO_TITLE_MAX))
}
function generateDescription() {
  const title = String(form.title ?? '').trim()
  if (!title) return
  setMeta('description', `${title}。`.slice(0, SEO_DESC_MAX))
}

const seoPreviewUrl = computed(() =>
  pageSlug.value ? `${window.location.origin}/site/${pageSlug.value}` : '',
)

const form = reactive<Record<string, unknown>>({})
const error = ref('')
const notice = ref('')
const saving = ref(false)
const status = ref('published')
const versions = ref<Version[]>([])
const metaKeys = new Set([
  'id', 'createdAt', 'updatedAt', 'status', 'versionId', 'docId', 'createdBy',
])

function applyDoc(data: Record<string, unknown>) {
  for (const key of Object.keys(form)) delete form[key]
  for (const [key, value] of Object.entries(data)) {
    if (!metaKeys.has(key)) form[key] = value
  }
}

async function loadVersions() {
  try {
    const result = await api.listVersions(slug.value, id.value)
    versions.value = result.versions
  } catch (cause) {
    error.value = cause instanceof ApiError ? cause.message : '加载版本失败'
  }
}

const loading = ref(false)
const activeTab = ref<'edit' | 'seo' | 'versions' | 'api'>('edit')
const apiUrl = computed(() => `${window.location.origin}/api/${slug.value}/${id.value}`)

watch([slug, id], () => {
  activeTab.value = 'edit'
})

async function load() {
  error.value = ''
  notice.value = ''
  for (const key of Object.keys(form)) delete form[key]
  if (isNew.value) return
  loading.value = true
  try {
    const doc = await api.get(slug.value, id.value)
    status.value = String(doc.status ?? 'published')
    applyDoc(doc)
    await loadVersions()
  } catch (cause) {
    error.value = cause instanceof ApiError ? cause.message : '加载文档失败'
  } finally {
    loading.value = false
  }
}

watch([slug, id], load, { immediate: true })

function payload(): Record<string, unknown> {
  const data: Record<string, unknown> = {}
  for (const field of collection.value?.fields ?? []) {
    const value = form[field.name]
    if (field.private && (value === '' || value === null || value === undefined)) continue
    data[field.name] = value ?? null
  }
  return data
}

async function changePassword() {
  if (passwordSaving.value) return
  passwordError.value = ''
  passwordNotice.value = ''
  if (isSelf.value && !passwordCurrent.value) {
    passwordError.value = '请输入当前密码'
    return
  }
  if (passwordNext.value.length < 8) {
    passwordError.value = '新密码至少 8 个字符'
    return
  }
  if (passwordNext.value !== passwordConfirm.value) {
    passwordError.value = '两次输入的新密码不一致'
    return
  }
  passwordSaving.value = true
  try {
    await api.changePassword({
      current_password: isSelf.value ? passwordCurrent.value : undefined,
      new_password: passwordNext.value,
      user_id: id.value,
    })
    passwordCurrent.value = ''
    passwordNext.value = ''
    passwordConfirm.value = ''
    passwordNotice.value = isSelf.value ? '密码已修改，当前会话保留' : '密码已重置，该用户的登录会话已失效'
  } catch (cause) {
    passwordError.value = cause instanceof ApiError ? cause.message : '修改密码失败'
  } finally {
    passwordSaving.value = false
  }
}

async function save() {
  if (saving.value || loading.value) return
  saving.value = true
  error.value = ''
  notice.value = ''
  try {
    if (isNew.value) {
      const created = await api.create(slug.value, payload())
      await router.push(`/collections/${slug.value}/${created.id}`)
      notice.value = '创建成功'
    } else {
      await api.update(slug.value, id.value, payload())
      notice.value = '保存成功'
    }
  } catch (cause) {
    error.value = cause instanceof ApiError ? cause.message : '保存失败'
  } finally {
    saving.value = false
  }
}

async function saveDraft() {
  if (saving.value) return
  saving.value = true
  error.value = ''
  notice.value = ''
  try {
    const version = await api.saveDraft(slug.value, id.value, payload())
    versions.value = [version, ...versions.value.filter((item) => item.versionId !== version.versionId)]
    notice.value = '草稿已保存，可在版本历史中预览或发布'
    activeTab.value = 'versions'
  } catch (cause) {
    error.value = cause instanceof ApiError ? cause.message : '保存草稿失败'
  } finally {
    saving.value = false
  }
}

async function previewVersion(versionId: string) {
  try {
    const version = await api.getVersion(slug.value, id.value, versionId)
    applyDoc(version)
    activeTab.value = 'edit'
    notice.value = '已载入草稿内容（尚未发布，修改后可再次保存草稿）'
  } catch (cause) {
    error.value = cause instanceof ApiError ? cause.message : '载入草稿失败'
  }
}

async function publishVersion(versionId: string) {
  try {
    const doc = await api.publishVersion(slug.value, id.value, versionId)
    status.value = String(doc.status ?? 'published')
    applyDoc(doc)
    await loadVersions()
    notice.value = '版本已发布'
  } catch (cause) {
    error.value = cause instanceof ApiError ? cause.message : '发布失败'
  }
}

async function remove() {
  if (!window.confirm('确认删除该文档吗？')) return
  try {
    await api.remove(slug.value, id.value)
    await router.push(`/collections/${slug.value}`)
  } catch (cause) {
    error.value = cause instanceof ApiError ? cause.message : '删除失败'
  }
}
</script>

<template>
  <div class="page-head">
    <div>
      <h1 class="page-title">{{ isNew ? '新建' : '编辑' }} · {{ collection?.label || slug }}</h1>
      <p class="page-subtitle">
        {{ isNew ? '按 schema 自动生成表单' : `ID: ${id} · 状态：${status === 'draft' ? '草稿' : '已发布'}` }}
      </p>
    </div>
    <div style="display: flex; gap: 8px">
      <button v-if="canChangePassword" class="btn btn-outline" type="button" @click="showPassword = !showPassword">
        修改密码
      </button>
      <button class="btn btn-outline" @click="router.push(`/collections/${slug}`)">返回列表</button>
    </div>
  </div>

  <div v-if="error" class="alert alert-error">{{ error }}</div>
  <div v-if="notice" class="alert alert-info">{{ notice }}</div>

  <div v-if="canChangePassword && showPassword" class="card card-body" style="max-width: 680px; margin-bottom: 18px">
    <h2 class="section-title">修改密码</h2>
    <p class="field-hint" style="margin-bottom: 16px">
      {{ isSelf ? "修改自己的密码需要验证当前密码。修改后其他设备上的登录会失效。" : "你是管理员，可以直接重置该用户的密码，不需要旧密码。重置后该用户的所有登录会话会失效。" }}
    </p>
    <div v-if="passwordError" class="alert alert-error">{{ passwordError }}</div>
    <div v-if="passwordNotice" class="alert alert-info">{{ passwordNotice }}</div>
    <form class="field-list" @submit.prevent="changePassword">
      <div v-if="isSelf" class="field-row">
        <label>当前密码</label>
        <input v-model="passwordCurrent" type="password" autocomplete="current-password" required />
      </div>
      <div class="field-row">
        <label>新密码</label>
        <input v-model="passwordNext" type="password" autocomplete="new-password" minlength="8" required />
        <div class="field-hint">至少 8 个字符。</div>
      </div>
      <div class="field-row">
        <label>确认新密码</label>
        <input v-model="passwordConfirm" type="password" autocomplete="new-password" minlength="8" required />
      </div>
      <div class="form-actions">
        <button class="btn btn-primary" type="submit" :disabled="passwordSaving">
          {{ passwordSaving ? "保存中…" : "保存新密码" }}
        </button>
        <button class="btn btn-outline" type="button" @click="showPassword = false">取消</button>
      </div>
    </form>
  </div>

  <div v-if="!collection" class="card empty-state">
    <strong>未找到集合定义</strong>
    <span>请检查后端 schema 配置。</span>
  </div>

  <template v-else>
    <div v-if="!isNew" class="doc-tabs">
      <button
        class="doc-tab"
        :class="{ active: activeTab === 'edit' }"
        type="button"
        @click="activeTab = 'edit'"
      >编辑</button>
      <button
        v-if="seoField"
        class="doc-tab"
        :class="{ active: activeTab === 'seo' }"
        type="button"
        @click="activeTab = 'seo'"
      >SEO</button>
      <button
        class="doc-tab"
        :class="{ active: activeTab === 'versions' }"
        type="button"
        @click="activeTab = 'versions'"
      >版本历史 ({{ versions.length }})</button>
      <button
        class="doc-tab"
        :class="{ active: activeTab === 'api' }"
        type="button"
        @click="activeTab = 'api'"
      >API</button>
    </div>

    <form v-if="activeTab === 'edit'" class="card card-body" @submit.prevent="save">
      <div v-if="loading" class="field-hint">加载中…</div>
      <div v-else class="field-list">
        <FieldControl
          v-for="field in collection.fields.filter((f) => f.name !== 'meta')"
          :key="field.name"
          :field="field"
          :model-value="form[field.name]"
          @update:model-value="form[field.name] = $event"
        />
      </div>

      <div class="form-actions">
        <button class="btn btn-primary" type="submit" :disabled="saving || loading">
          {{ loading ? '加载中…' : saving ? '保存中…' : isNew ? '创建' : '保存' }}
        </button>
        <button v-if="!isNew" class="btn btn-outline" type="button" :disabled="saving || loading" @click="saveDraft">
          保存草稿
        </button>
        <button
          v-if="!isNew && slug === 'pages' && pageSlug"
          class="btn btn-outline"
          type="button"
          @click="preview"
        >
          预览
        </button>
        <button v-if="!isNew" class="btn btn-danger" type="button" @click="remove">删除</button>
      </div>
    </form>

    <div v-if="activeTab === 'seo' && !isNew && seoField" class="card card-body seo-panel">
      <div class="version-head">
        <strong>SEO</strong>
        <span class="field-hint">{{ seoPassed }}/3 检查通过</span>
      </div>

      <div class="seo-field">
        <label>Title <span class="field-hint">— 自动生成</span></label>
        <input
          type="text"
          :value="seoTitle"
          placeholder="页面标题（建议 50-60 字符）"
          @input="setMeta('title', ($event.target as HTMLInputElement).value)"
        />
        <div class="seo-hint-row">
          <span class="field-hint">此文本应介于 50 和 60 个字符之间。如果有关联需要覆盖 meta 字段的默认值，可点击自动生成。</span>
          <button class="btn btn-ghost btn-sm" type="button" @click="generateTitle">自动生成</button>
        </div>
        <div class="seo-meter">
          <div class="seo-meter-track">
            <div
              class="seo-meter-fill"
              :class="{ ok: seoTitleOk }"
              :style="{ width: `${Math.min(seoTitle.length / SEO_TITLE_MAX * 100, 100)}%` }"
            />
          </div>
          <span class="field-hint">{{ seoTitle.length }}/{{ SEO_TITLE_MAX }} · {{ seoTitleOk ? '通过' : `还需 ${Math.max(SEO_TITLE_MIN - seoTitle.length, 0)} 字符` }}</span>
        </div>
      </div>

      <div class="seo-field">
        <label>Description <span class="field-hint">— 自动生成</span></label>
        <textarea
          :value="seoDescription"
          rows="4"
          placeholder="页面描述（建议 100-150 字符）"
          @input="setMeta('description', ($event.target as HTMLTextAreaElement).value)"
        />
        <div class="seo-hint-row">
          <span class="field-hint">此文本应介于 100 和 150 个字符之间。</span>
          <button class="btn btn-ghost btn-sm" type="button" @click="generateDescription">自动生成</button>
        </div>
        <div class="seo-meter">
          <div class="seo-meter-track">
            <div
              class="seo-meter-fill"
              :class="{ ok: seoDescriptionOk }"
              :style="{ width: `${Math.min(seoDescription.length / SEO_DESC_MAX * 100, 100)}%` }"
            />
          </div>
          <span class="field-hint">{{ seoDescription.length }}/{{ SEO_DESC_MAX }} · {{ seoDescriptionOk ? '通过' : `还需 ${Math.max(SEO_DESC_MIN - seoDescription.length, 0)} 字符` }}</span>
        </div>
      </div>

      <div class="seo-field">
        <label>Meta Image <span class="field-hint">— 分享图</span></label>
        <FieldControl
          v-for="sub in (seoField.sub_fields ?? []).filter((f) => f.name === 'ogImage')"
          :key="sub.name"
          :field="sub"
          :model-value="metaValue[sub.name]"
          @update:model-value="setMeta(sub.name, $event)"
        />
        <div class="field-hint">社交分享时显示的图片，建议尺寸 1200×630 像素。</div>
      </div>

      <div class="seo-preview">
        <strong>预览</strong>
        <span class="field-hint">其他搜索引擎可能根据内容显示相关性不同的预览。</span>
        <div class="seo-preview-card">
          <div class="seo-preview-url">{{ seoPreviewUrl }}</div>
          <div class="seo-preview-title">{{ seoTitle || String(form.title ?? '') }}</div>
          <div class="seo-preview-desc">{{ seoDescription }}</div>
        </div>
      </div>

      <div class="form-actions">
        <button class="btn btn-primary" type="button" :disabled="saving || loading" @click="save">
          {{ loading ? '加载中…' : saving ? '保存中…' : '保存 SEO' }}
        </button>
      </div>
    </div>

    <div v-if="activeTab === 'versions' && !isNew" class="card card-body version-panel">
      <div class="version-head">
        <strong>版本历史</strong>
        <span class="field-hint">草稿不会改变已发布内容</span>
      </div>
      <div v-if="!versions.length" class="field-hint">暂无草稿版本，点击「编辑」页的「保存草稿」创建。</div>
      <div v-for="version in versions" :key="version.versionId" class="version-row">
        <div class="version-meta">
          <span>{{ version.createdAt }}</span>
          <span class="field-hint">{{ version.createdBy || '未知作者' }}</span>
        </div>
        <div class="version-actions">
          <button class="btn btn-ghost btn-sm" type="button" @click="previewVersion(version.versionId)">载入</button>
          <button class="btn btn-outline btn-sm" type="button" @click="publishVersion(version.versionId)">发布</button>
        </div>
      </div>
    </div>

    <div v-if="activeTab === 'api' && !isNew" class="card card-body">
      <ApiPanel :url="apiUrl" />
    </div>
  </template>
</template>
