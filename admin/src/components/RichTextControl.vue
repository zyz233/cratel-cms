<script setup lang="ts">
import { computed, nextTick, ref } from 'vue'
import type { FieldDef } from '../api/client'

const props = defineProps<{ field: FieldDef; modelValue: unknown }>()
const emit = defineEmits<{ 'update:modelValue': [value: unknown] }>()

const textarea = ref<HTMLTextAreaElement | null>(null)
const previewMode = ref(false)
const source = computed(() =>
  props.modelValue === null || props.modelValue === undefined ? '' : String(props.modelValue),
)

async function insert(before: string, after: string, placeholder: string) {
  if (previewMode.value) {
    previewMode.value = false
    await nextTick()
  }
  const element = textarea.value
  if (!element) return
  const value = source.value
  const start = element.selectionStart
  const end = element.selectionEnd
  const selected = value.slice(start, end) || placeholder
  emit('update:modelValue', value.slice(0, start) + before + selected + after + value.slice(end))
  nextTick(() => {
    element.focus()
    const position = start + before.length + selected.length
    element.setSelectionRange(position, position)
  })
}

function escapeHtml(value: string): string {
  return value
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;')
}

/// 先整体转义再做受控替换，避免 v-html 渲染未净化输入。
function renderMarkdown(src: string): string {
  let html = escapeHtml(src)
  html = html.replace(/\[([^\]]+)\]\(([^)]+)\)/g, (_match, label: string, url: string) => {
    const href = /^(\/|https?:\/\/)/.test(url) ? url : ''
    return href ? `<a href="${href}">${label}</a>` : label
  })
  html = html.replace(/\*\*([^*]+)\*\*/g, (_match, inner: string) => `<strong>${inner}</strong>`)
  html = html.replace(/\*([^*]+)\*/g, (_match, inner: string) => `<em>${inner}</em>`)

  let output = ''
  let inList = false
  for (const raw of html.split('\n')) {
    const line = raw.trim()
    if (!line) {
      if (inList) {
        output += '</ul>'
        inList = false
      }
      continue
    }
    const heading = line.match(/^##?\s+(.*)$/)
    if (heading) {
      if (inList) {
        output += '</ul>'
        inList = false
      }
      output += `<h3>${heading[1]}</h3>`
      continue
    }
    const item = line.match(/^[-*]\s+(.*)$/)
    if (item) {
      if (!inList) {
        output += '<ul>'
        inList = true
      }
      output += `<li>${item[1]}</li>`
      continue
    }
    if (inList) {
      output += '</ul>'
      inList = false
    }
    output += `<p>${line}</p>`
  }
  if (inList) output += '</ul>'
  return output
}
</script>

<template>
  <div class="rich-editor">
    <div class="rich-toolbar">
      <button type="button" class="btn btn-ghost btn-sm" @click="insert('## ', '', '小标题')">H</button>
      <button type="button" class="btn btn-ghost btn-sm" @click="insert('**', '**', '粗体文字')">
        <strong>B</strong>
      </button>
      <button type="button" class="btn btn-ghost btn-sm" @click="insert('*', '*', '斜体文字')">
        <em>I</em>
      </button>
      <button type="button" class="btn btn-ghost btn-sm" @click="insert('- ', '', '列表项')">列表</button>
      <button type="button" class="btn btn-ghost btn-sm" @click="insert('[', '](https://)', '链接文字')">
        链接
      </button>
      <div class="rich-tabs">
        <button
          type="button"
          class="btn btn-ghost btn-sm"
          :class="{ active: !previewMode }"
          @click="previewMode = false"
        >
          编辑
        </button>
        <button
          type="button"
          class="btn btn-ghost btn-sm"
          :class="{ active: previewMode }"
          @click="previewMode = true"
        >
          预览
        </button>
      </div>
    </div>
    <textarea
      v-if="!previewMode"
      ref="textarea"
      :value="source"
      rows="10"
      spellcheck="false"
      @input="emit('update:modelValue', ($event.target as HTMLTextAreaElement).value)"
    />
    <div v-else class="rich-preview" v-html="renderMarkdown(source)" />
    <div class="field-hint">支持 # 标题、- 列表、**粗体**、*斜体*、[链接](URL)</div>
  </div>
</template>
