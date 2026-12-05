<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { api, ApiError, type Doc, type FieldDef } from '../api/client'
import { schema } from '../store'

const props = defineProps<{ field: FieldDef; modelValue: unknown }>()
const emit = defineEmits<{ 'update:modelValue': [value: unknown] }>()

const docs = ref<Doc[]>([])
const error = ref('')
const uploading = ref(false)

const isUpload = computed(() => props.field.field_type === 'upload')
const multiple = computed(() => Array.isArray(props.modelValue))
const selected = computed<string[]>(() => {
  const value = props.modelValue
  if (Array.isArray(value)) return value.filter((item): item is string => typeof item === 'string')
  return typeof value === 'string' && value ? [value] : []
})

const titleField = computed(() => {
  const target = schema.value?.collections.find((item) => item.slug === props.field.relation)
  return target?.use_as_title || (isUpload.value ? 'filename' : 'title')
})

function label(doc: Doc): string {
  const candidate = doc[titleField.value]
  return String(candidate ?? doc.filename ?? doc.title ?? doc.email ?? doc.id)
}

async function load() {
  if (!props.field.relation) return
  try {
    const result = await api.list(props.field.relation, new URLSearchParams({ limit: '100' }))
    docs.value = result.docs
  } catch (cause) {
    error.value = cause instanceof ApiError ? cause.message : '加载关联文档失败'
  }
}
onMounted(load)

function setSingle(event: Event) {
  emit('update:modelValue', (event.target as HTMLSelectElement).value)
}

function setMulti(index: number, event: Event) {
  const next = [...selected.value]
  next[index] = (event.target as HTMLSelectElement).value
  emit('update:modelValue', next)
}

function addMulti() {
  emit('update:modelValue', [...selected.value, ''])
}

function removeMulti(index: number) {
  emit('update:modelValue', selected.value.filter((_, i) => i !== index))
}

function toggleMultiple() {
  if (multiple.value) {
    emit('update:modelValue', selected.value[0] ?? '')
  } else {
    const id = selected.value[0] ?? ''
    emit('update:modelValue', id ? [id] : [''])
  }
}

async function onFile(event: Event) {
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]
  if (!file || !props.field.relation) return
  uploading.value = true
  error.value = ''
  try {
    const doc = await api.upload(props.field.relation, file)
    await load()
    emit('update:modelValue', multiple.value ? [...selected.value, doc.id] : doc.id)
  } catch (cause) {
    error.value = cause instanceof ApiError ? cause.message : '上传失败'
  } finally {
    uploading.value = false
    input.value = ''
  }
}
</script>

<template>
  <div class="relation-control">
    <div v-if="error" class="field-hint">{{ error }}</div>

    <template v-if="multiple">
      <div v-for="(id, index) in selected" :key="index" class="relation-row">
        <select :value="id" @change="setMulti(index, $event)">
          <option value="">请选择</option>
          <option v-for="doc in docs" :key="doc.id" :value="doc.id">{{ label(doc) }}</option>
        </select>
        <button type="button" class="btn btn-ghost btn-sm" @click="removeMulti(index)">移除</button>
      </div>
      <button type="button" class="btn btn-outline btn-sm" @click="addMulti">+ 添加关联</button>
    </template>
    <select v-else :value="selected[0] ?? ''" @change="setSingle">
      <option value="">请选择</option>
      <option v-for="doc in docs" :key="doc.id" :value="doc.id">{{ label(doc) }}</option>
    </select>

    <div class="relation-tools">
      <button type="button" class="btn btn-ghost btn-sm" @click="toggleMultiple">
        {{ multiple ? '切换为单选' : '切换为多选' }}
      </button>
      <label v-if="isUpload" class="upload-inline">
        {{ uploading ? '上传中…' : '上传新文件' }}
        <input type="file" hidden @change="onFile" />
      </label>
    </div>
    <div class="field-hint">关联集合：{{ field.relation }}</div>
  </div>
</template>
