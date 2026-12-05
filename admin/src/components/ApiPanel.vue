<script setup lang="ts">
import { ref, watch } from 'vue'

const props = defineProps<{ url: string }>()

const draft = ref(false)
const depth = ref(2)
const json = ref('')
const loading = ref(false)
const copied = ref(false)

async function load() {
  loading.value = true
  const params = new URLSearchParams()
  if (draft.value) params.set('draft', 'true')
  if (Number.isFinite(depth.value)) params.set('depth', String(depth.value))
  try {
    const response = await fetch(`${props.url}?${params.toString()}`, {
      credentials: 'include',
    })
    json.value = JSON.stringify(await response.json(), null, 2)
  } catch (cause) {
    json.value = cause instanceof Error ? cause.message : String(cause)
  } finally {
    loading.value = false
  }
}

watch(() => props.url, load, { immediate: true })

async function copyUrl() {
  try {
    await navigator.clipboard.writeText(props.url)
    copied.value = true
    window.setTimeout(() => { copied.value = false }, 1500)
  } catch {
    copied.value = false
  }
}
</script>

<template>
  <div class="api-panel">
    <div class="api-toolbar">
      <div class="api-url"><code>{{ url }}</code></div>
      <button class="btn btn-outline btn-sm" type="button" @click="copyUrl">
        {{ copied ? '已复制' : '复制地址' }}
      </button>
    </div>
    <div class="api-options">
      <label class="checkbox-row">
        <input v-model="draft" type="checkbox" @change="load" />
        <span>draft</span>
      </label>
      <label class="api-depth">
        <span>depth</span>
        <input v-model.number="depth" type="number" min="0" max="10" @change="load" />
      </label>
      <button class="btn btn-ghost btn-sm" type="button" :disabled="loading" @click="load">
        {{ loading ? '加载中…' : '刷新' }}
      </button>
    </div>
    <pre class="api-json">{{ json || '加载中…' }}</pre>
  </div>
</template>
