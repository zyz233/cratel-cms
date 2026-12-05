<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { api, ApiError, type Doc, type ListResult } from '../api/client'

type View = 'grid' | 'table'

const view = ref<View>('grid')
const docs = ref<Doc[]>([])
const result = ref<ListResult | null>(null)
const page = ref(1)
const limit = ref(24)
const error = ref('')
const notice = ref('')
const uploading = ref(false)

async function load() {
  error.value = ''
  try {
    const params = new URLSearchParams({ page: String(page.value), limit: String(limit.value) })
    const data = await api.list('media', params)
    result.value = data
    docs.value = data.docs
  } catch (cause) {
    error.value = cause instanceof ApiError ? cause.message : '加载媒体失败'
  }
}

function switchView(next: View) {
  if (view.value === next) return
  view.value = next
  page.value = 1
  load()
}

function goPage(next: number) {
  page.value = next
  load()
}

async function onFile(event: Event) {
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]
  if (!file) return
  uploading.value = true
  error.value = ''
  notice.value = ''
  try {
    await api.upload('media', file)
    notice.value = `已上传 ${file.name}`
    page.value = 1
    await load()
  } catch (cause) {
    error.value = cause instanceof ApiError ? cause.message : '上传失败'
  } finally {
    uploading.value = false
    input.value = ''
  }
}

async function remove(doc: Doc) {
  if (!window.confirm(`确认删除 ${String(doc.filename ?? doc.id)} 吗？`)) return
  try {
    await api.remove('media', doc.id)
    await load()
  } catch (cause) {
    error.value = cause instanceof ApiError ? cause.message : '删除失败'
  }
}

async function copyId(doc: Doc) {
  try {
    await navigator.clipboard.writeText(doc.id)
    notice.value = `已复制 ID: ${doc.id}`
  } catch {
    notice.value = `文件 ID: ${doc.id}`
  }
}

function thumb(doc: Doc): string {
  const sizes = doc.sizes as Record<string, { url?: string }> | undefined
  const thumbnail = sizes?.thumbnail?.url
  return thumbnail || (String(doc.mime_type ?? '').startsWith('image/') ? `/media/${doc.id}` : '')
}

onMounted(load)
</script>

<template>
  <div class="page-head">
    <div>
      <h1 class="page-title">媒体库</h1>
      <p class="page-subtitle">上传、预览与管理文件，复制 ID 可在页面区块中引用</p>
    </div>
    <div class="media-head-actions">
      <button class="btn btn-outline btn-sm" :class="{ active: view === 'grid' }" @click="switchView('grid')">
        网格视图
      </button>
      <button class="btn btn-outline btn-sm" :class="{ active: view === 'table' }" @click="switchView('table')">
        表格视图
      </button>
      <label class="btn btn-primary">
        {{ uploading ? '上传中…' : '上传文件' }}
        <input type="file" hidden @change="onFile" />
      </label>
    </div>
  </div>

  <div v-if="error" class="alert alert-error">{{ error }}</div>
  <div v-if="notice" class="alert alert-info">{{ notice }}</div>

  <div v-if="!docs.length" class="card empty-state">
    <strong>媒体库为空</strong>
    <span>点击右上角「上传文件」添加图片或视频。</span>
  </div>

  <div v-else-if="view === 'grid'" class="media-grid">
    <div v-for="doc in docs" :key="doc.id" class="media-card">
      <div class="media-thumb">
        <img v-if="thumb(doc)" :src="thumb(doc)" :alt="String(doc.alt ?? doc.filename ?? '')" />
        <span v-else>📄 {{ String(doc.mime_type ?? '文件') }}</span>
      </div>
      <div class="media-info">
        <div class="media-name">{{ String(doc.filename ?? doc.id) }}</div>
        <div class="media-meta">{{ String(doc.mime_type ?? '') }} · {{ String(doc.size ?? '') }} B</div>
      </div>
      <div class="media-actions">
        <button class="btn btn-ghost btn-sm" @click="copyId(doc)">复制 ID</button>
        <button class="btn btn-ghost btn-sm" @click="remove(doc)">删除</button>
      </div>
    </div>
  </div>

  <div v-else class="card table-wrap">
    <table class="media-table">
      <thead>
        <tr>
          <th>预览</th>
          <th>文件名</th>
          <th>类型</th>
          <th>大小</th>
          <th>操作</th>
        </tr>
      </thead>
      <tbody>
        <tr v-for="doc in docs" :key="doc.id">
          <td>
            <img v-if="thumb(doc)" class="media-table-thumb" :src="thumb(doc)" :alt="String(doc.alt ?? doc.filename ?? '')" />
            <span v-else class="media-table-file">📄</span>
          </td>
          <td class="media-table-name">{{ String(doc.filename ?? doc.id) }}</td>
          <td>{{ String(doc.mime_type ?? '') }}</td>
          <td>{{ String(doc.size ?? '') }} B</td>
          <td class="media-table-actions">
            <button class="btn btn-ghost btn-sm" @click="copyId(doc)">复制 ID</button>
            <button class="btn btn-ghost btn-sm" @click="remove(doc)">删除</button>
          </td>
        </tr>
      </tbody>
    </table>
  </div>

  <div v-if="docs.length" class="pagination">
    <span>共 {{ result?.totalDocs ?? 0 }} 条</span>
    <button class="btn btn-outline btn-sm" :disabled="page <= 1" @click="goPage(page - 1)">上一页</button>
    <span>第 {{ page }} / {{ Math.max(result?.totalPages ?? 1, 1) }} 页</span>
    <button class="btn btn-outline btn-sm" :disabled="!result?.hasNextPage" @click="goPage(page + 1)">下一页</button>
  </div>
</template>
