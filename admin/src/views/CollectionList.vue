<script setup lang="ts">
import { computed, onMounted, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { api, ApiError, type Doc, type ListResult } from '../api/client'
import { schema } from '../store'

const route = useRoute()
const router = useRouter()

const slug = computed(() => String(route.params.slug ?? ''))
const collection = computed(() =>
  schema.value?.collections.find((item) => item.slug === slug.value) ?? null,
)
const isAuthCollection = computed(() => collection.value?.auth === true)

const columns = computed(() => {
  const def = collection.value
  if (!def) return [] as string[]
  const names = [def.use_as_title, ...def.fields.filter((f) => !f.private).map((f) => f.name)]
    .filter((name): name is string => Boolean(name))
  return [...new Set(names)].slice(0, 5)
})
const filterableFields = computed(() => {
  const def = collection.value
  if (!def) return [] as string[]
  const scalar = def.fields
    .filter((f) => !f.private && ['text', 'number', 'select', 'date', 'boolean'].includes(f.field_type))
    .map((f) => f.name)
  return [...new Set([def.use_as_title, ...scalar].filter((name): name is string => Boolean(name)))]
})
function fieldLabel(name: string): string {
  return collection.value?.fields.find((f) => f.name === name)?.label || name
}

const result = ref<ListResult | null>(null)
const error = ref('')
const page = ref(1)
const limit = ref(10)
const search = ref('')
const sortField = ref('')
const sortDesc = ref(false)
const showFilters = ref(false)
const filterField = ref('')
const filterValue = ref('')
const activeFilters = ref<Record<string, string>>({})

const hasCriteria = computed(
  () => Boolean(search.value) || Boolean(sortField.value) || Object.keys(activeFilters.value).length > 0,
)

function display(value: unknown, name = ''): string {
  if (value === null || value === undefined || value === '') return '—'
  const type = collection.value?.fields.find((field) => field.name === name)?.field_type ?? ''
  if (type === 'blocks' && Array.isArray(value)) {
    const types = value
      .map((block) => (block as Record<string, unknown> | null)?.blockType)
      .filter((item): item is string => typeof item === 'string' && item.length > 0)
    return `${value.length} 个区块${types.length ? ` · ${types.slice(0, 3).join('、')}` : ''}`
  }
  if (Array.isArray(value)) return `${value.length} 项`
  if (typeof value === 'object') return type === 'group' || type === 'json' ? '对象' : '—'
  const text = String(value)
  return text.length > 80 ? `${text.slice(0, 80)}…` : text
}

async function load() {
  error.value = ''
  const params = new URLSearchParams({ page: String(page.value), limit: String(limit.value) })
  if (search.value.trim()) params.set('q', search.value.trim())
  if (sortField.value) params.set('sort', `${sortDesc.value ? '-' : ''}${sortField.value}`)
  for (const [field, value] of Object.entries(activeFilters.value)) {
    if (value) params.set(field, value)
  }
  try {
    result.value = await api.list(slug.value, params)
  } catch (cause) {
    error.value = cause instanceof ApiError ? cause.message : '加载列表失败'
  }
}

function reset() {
  search.value = ''
  sortField.value = ''
  sortDesc.value = false
  activeFilters.value = {}
  page.value = 1
  load()
}

function applyFilter() {
  if (filterField.value && filterValue.value.trim()) {
    activeFilters.value = { ...activeFilters.value, [filterField.value]: filterValue.value.trim() }
    filterField.value = ''
    filterValue.value = ''
  }
  page.value = 1
  load()
}

function removeFilter(name: string) {
  const next = { ...activeFilters.value }
  delete next[name]
  activeFilters.value = next
  page.value = 1
  load()
}

async function remove(doc: Doc) {
  if (!window.confirm(`确认删除 ${doc.id} 吗？`)) return
  try {
    await api.remove(slug.value, doc.id)
    await load()
  } catch (cause) {
    error.value = cause instanceof ApiError ? cause.message : '删除失败'
  }
}

onMounted(load)
watch(slug, () => {
  page.value = 1
  search.value = ''
  sortField.value = ''
  activeFilters.value = {}
  load()
})
</script>

<template>
  <div class="page-head">
    <div>
      <h1 class="page-title">{{ collection?.label || slug }}</h1>
      <p class="page-subtitle">
        {{ collection ? `${collection.fields.length} 个字段` : '未在 schema 中找到该集合' }}
      </p>
    </div>
    <button class="btn btn-primary" @click="router.push(`/collections/${slug}/new`)">
      {{ isAuthCollection ? '新建用户' : '新建文档' }}
    </button>
  </div>

  <div v-if="error" class="alert alert-error">{{ error }}</div>

  <div class="list-toolbar">
    <input
      v-model="search"
      type="text"
      placeholder="搜索文档（含区块内容）"
      @keyup.enter="page = 1; load()"
    />
    <button class="btn btn-primary btn-sm" @click="page = 1; load()">搜索</button>
    <select v-model="sortField" @change="page = 1; load()">
      <option value="">排序字段</option>
      <option v-for="name in filterableFields" :key="name" :value="name">{{ fieldLabel(name) }}</option>
    </select>
    <button class="btn btn-outline btn-sm" @click="sortDesc = !sortDesc; page = 1; load()">
      {{ sortDesc ? '降序 ↓' : '升序 ↑' }}
    </button>
    <button class="btn btn-outline btn-sm" @click="showFilters = !showFilters">
      筛选{{ Object.keys(activeFilters).length ? ` (${Object.keys(activeFilters).length})` : '' }}
    </button>
    <button v-if="hasCriteria" class="btn btn-ghost btn-sm" @click="reset">重置</button>
  </div>

  <div v-if="showFilters" class="filter-panel">
    <select v-model="filterField">
      <option value="">选择字段</option>
      <option v-for="name in filterableFields" :key="name" :value="name">{{ fieldLabel(name) }}</option>
    </select>
    <input v-model="filterValue" type="text" placeholder="等值匹配" @keyup.enter="applyFilter" />
    <button class="btn btn-primary btn-sm" @click="applyFilter">添加条件</button>
    <div class="filter-tags">
      <span v-for="(value, name) in activeFilters" :key="name" class="filter-tag">
        {{ fieldLabel(name) }}: {{ value }}
        <button type="button" @click="removeFilter(name)">×</button>
      </span>
    </div>
  </div>

  <div class="card">
    <div class="table-wrap">
      <table>
        <thead>
          <tr>
            <th v-for="name in columns" :key="name">{{ fieldLabel(name) }}</th>
            <th style="text-align: right">操作</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="doc in result?.docs ?? []" :key="doc.id">
            <td v-for="name in columns" :key="name">
              <router-link
                v-if="name === collection?.use_as_title"
                :to="`/collections/${slug}/${doc.id}`"
                class="cell-title"
              >
                {{ display(doc[name], name) }}
              </router-link>
              <span v-else>{{ display(doc[name], name) }}</span>
            </td>
            <td>
              <div class="row-actions">
                <router-link class="btn btn-ghost btn-sm" :to="`/collections/${slug}/${doc.id}`">
                  编辑
                </router-link>
                <button class="btn btn-danger btn-sm" @click="remove(doc)">删除</button>
              </div>
            </td>
          </tr>
          <tr v-if="!result?.docs?.length">
            <td :colspan="columns.length + 1">
              <div class="empty-state">
                <strong>暂无文档</strong>
                <span>点击右上角「{{ isAuthCollection ? '新建用户' : '新建文档' }}」创建第一条记录。</span>
              </div>
            </td>
          </tr>
        </tbody>
      </table>
    </div>
    <div class="pagination">
      <span>共 {{ result?.totalDocs ?? 0 }} 条</span>
      <button class="btn btn-outline btn-sm" :disabled="page <= 1" @click="page--; load()">上一页</button>
      <span>第 {{ page }} / {{ Math.max(result?.totalPages ?? 1, 1) }} 页</span>
      <button
        class="btn btn-outline btn-sm"
        :disabled="!result?.hasNextPage"
        @click="page++; load()"
      >
        下一页
      </button>
    </div>
  </div>
</template>
