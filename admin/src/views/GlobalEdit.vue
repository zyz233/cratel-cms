<script setup lang="ts">
import { computed, reactive, ref, watch } from 'vue'
import { useRoute } from 'vue-router'
import FieldControl from '../components/FieldControl.vue'
import ApiPanel from '../components/ApiPanel.vue'
import { api, ApiError, type Doc } from '../api/client'
import { schema } from '../store'

const route = useRoute()
const slug = computed(() => String(route.params.slug ?? ''))
const globalDef = computed(
  () => schema.value?.globals.find((item) => item.slug === slug.value) ?? null,
)

const form = reactive<Record<string, unknown>>({})
const error = ref('')
const notice = ref('')
const saving = ref(false)
const loading = ref(false)
const activeTab = ref<'edit' | 'api'>('edit')
const apiUrl = computed(() => `${window.location.origin}/api/globals/${slug.value}`)

watch(slug, () => {
  activeTab.value = 'edit'
})

async function load() {
  loading.value = true
  error.value = ''
  notice.value = ''
  for (const key of Object.keys(form)) delete form[key]
  try {
    const data = await api.getGlobal(slug.value)
    for (const [key, value] of Object.entries(data)) form[key] = value
  } catch (cause) {
    error.value = cause instanceof ApiError ? cause.message : '加载全局配置失败'
  } finally {
    loading.value = false
  }
}

watch(slug, load, { immediate: true })

function payload(): Record<string, unknown> {
  const data: Record<string, unknown> = {}
  for (const field of globalDef.value?.fields ?? []) {
    if (!(field.name in form)) continue
    data[field.name] = form[field.name]
  }
  return data
}

async function save() {
  if (saving.value || loading.value) return
  saving.value = true
  error.value = ''
  notice.value = ''
  try {
    await api.updateGlobal(slug.value, payload())
    notice.value = '保存成功，官网刷新后生效'
  } catch (cause) {
    error.value = cause instanceof ApiError ? cause.message : '保存失败'
  } finally {
    saving.value = false
  }
}
</script>

<template>
  <div class="page-head">
    <div>
      <h1 class="page-title">{{ globalDef?.label || slug }}</h1>
      <p class="page-subtitle">全局单例配置 · 官网页面自动读取最新值</p>
    </div>
  </div>

  <div v-if="error" class="alert alert-error">{{ error }}</div>
  <div v-if="notice" class="alert alert-info">{{ notice }}</div>

  <div v-if="!globalDef" class="card empty-state">
    <template v-if="!schema">
      <strong>配置加载中…</strong>
      <span>正在从后端读取 schema，请稍候。</span>
    </template>
    <template v-else>
      <strong>全局配置「{{ slug }}」在当前配置中不存在</strong>
      <span v-if="schema.globals.length">
        当前可用的全局配置：
        <router-link
          v-for="item in schema.globals"
          :key="item.slug"
          :to="`/globals/${item.slug}`"
          style="margin-left:8px"
        >{{ item.label || item.slug }}</router-link>
      </span>
      <span v-else>当前 content.toml 未定义任何全局配置。请在 content.toml 中添加 [[globals]]。</span>
    </template>
  </div>

  <template v-else>
    <div class="doc-tabs">
      <button
        class="doc-tab"
        :class="{ active: activeTab === 'edit' }"
        type="button"
        @click="activeTab = 'edit'"
      >编辑</button>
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
          v-for="field in globalDef.fields"
          :key="field.name"
          :field="field"
          :model-value="form[field.name]"
          @update:model-value="form[field.name] = $event"
        />
      </div>
      <div class="form-actions">
        <button class="btn btn-primary" type="submit" :disabled="saving || loading">
          {{ loading ? '加载中…' : saving ? '保存中…' : '保存' }}
        </button>
      </div>
    </form>

    <div v-if="activeTab === 'api'" class="card card-body">
      <ApiPanel :url="apiUrl" />
    </div>
  </template>
</template>
