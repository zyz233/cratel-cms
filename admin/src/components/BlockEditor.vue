<script setup lang="ts">
import { computed, ref } from 'vue'
import type { BlockDef, FieldDef } from '../api/client'
import { schema } from '../store'
import { getBlockRenderer } from './registry'
import FieldControl from './FieldControl.vue'

const props = defineProps<{ field: FieldDef; modelValue: unknown }>()
const emit = defineEmits<{ 'update:modelValue': [value: unknown] }>()

type BlockItem = Record<string, unknown> & { blockType: string }

const blocks = computed<BlockItem[]>(() => {
  const value = props.modelValue
  return Array.isArray(value) ? (value as BlockItem[]) : []
})

const available = computed<BlockDef[]>(() => {
  const all = schema.value?.blocks ?? []
  const allowed = props.field.allowed_blocks ?? []
  return allowed.length ? all.filter((block) => allowed.includes(block.slug)) : all
})

const pickerOpen = ref(false)
const collapsed = ref<Set<number>>(new Set())

function labelOf(block: BlockItem): string {
  return available.value.find((b) => b.slug === block.blockType)?.label ?? block.blockType
}

function definitionOf(block: BlockItem): BlockDef | undefined {
  return available.value.find((b) => b.slug === block.blockType)
}

function update(next: BlockItem[]) {
  emit('update:modelValue', next)
}

function addBlock(def: BlockDef) {
  const item: BlockItem = { blockType: def.slug }
  for (const field of def.fields) item[field.name] = field.field_type === 'boolean' ? false : null
  update([...blocks.value, item])
  pickerOpen.value = false
}

function removeBlock(index: number) {
  update(blocks.value.filter((_, i) => i !== index))
}

function move(index: number, delta: number) {
  const next = [...blocks.value]
  const target = index + delta
  if (target < 0 || target >= next.length) return
  ;[next[index], next[target]] = [next[target], next[index]]
  update(next)
}

function updateBlockField(index: number, name: string, value: unknown) {
  const next = blocks.value.map((item, i) => (i === index ? { ...item, [name]: value } : item))
  update(next)
}

function toggle(index: number) {
  const next = new Set(collapsed.value)
  if (next.has(index)) next.delete(index)
  else next.add(index)
  collapsed.value = next
}
</script>

<template>
  <div class="block-editor">
    <div class="block-toolbar">
      <span class="block-count">{{ blocks.length }} 个区块</span>
      <button class="btn btn-outline btn-sm" type="button" @click="pickerOpen = !pickerOpen">
        {{ pickerOpen ? '收起' : '+ 添加区块' }}
      </button>
    </div>

    <div v-if="pickerOpen" class="block-picker">
      <button
        v-for="def in available"
        :key="def.slug"
        class="block-picker-item"
        type="button"
        @click="addBlock(def)"
      >
        <span class="block-picker-icon">{{ def.icon ?? '▦' }}</span>
        <span>{{ def.label ?? def.slug }}</span>
      </button>
      <div v-if="!available.length" class="empty-state">未配置可用区块</div>
    </div>

    <div v-if="!blocks.length" class="block-empty">
      暂无区块，点击「添加区块」开始编排页面内容。
    </div>

    <div v-for="(block, index) in blocks" :key="index" class="block-item">
      <div class="block-header">
        <button class="block-collapse" type="button" @click="toggle(index)">
          {{ collapsed.has(index) ? '▸' : '▾' }}
        </button>
        <span class="block-title">{{ labelOf(block) }}</span>
        <span class="block-slug">{{ block.blockType }}</span>
        <div class="block-actions">
          <button class="btn btn-ghost btn-sm" type="button" :disabled="index === 0" @click="move(index, -1)">↑</button>
          <button
            class="btn btn-ghost btn-sm"
            type="button"
            :disabled="index === blocks.length - 1"
            @click="move(index, 1)"
          >
            ↓
          </button>
          <button class="btn btn-danger btn-sm" type="button" @click="removeBlock(index)">删除</button>
        </div>
      </div>

      <div v-if="!collapsed.has(index)" class="block-body">
        <template v-if="getBlockRenderer(block.blockType)">
          <component
            :is="getBlockRenderer(block.blockType)"
            :model-value="block"
            @update:model-value="updateBlockField(index, String($event?.key ?? ''), $event?.value ?? $event)"
          />
        </template>
        <div v-else class="field-list">
          <FieldControl
            v-for="subField in definitionOf(block)?.fields ?? []"
            :key="subField.name"
            :field="subField"
            :model-value="block[subField.name]"
            @update:model-value="updateBlockField(index, subField.name, $event)"
          />
        </div>
      </div>
    </div>
  </div>
</template>
