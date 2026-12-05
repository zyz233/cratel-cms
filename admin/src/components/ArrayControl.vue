<script setup lang="ts">
import { computed } from 'vue'
import type { FieldDef } from '../api/client'
import FieldControl from './FieldControl.vue'

const props = defineProps<{ field: FieldDef; modelValue: unknown }>()
const emit = defineEmits<{ 'update:modelValue': [value: unknown] }>()

const items = computed<Record<string, unknown>[]>(() =>
  Array.isArray(props.modelValue) ? (props.modelValue as Record<string, unknown>[]) : [],
)

function blankItem(): Record<string, unknown> {
  const item: Record<string, unknown> = {}
  for (const sub of props.field.sub_fields ?? []) {
    item[sub.name] = sub.field_type === 'array' ? [] : sub.field_type === 'group' ? {} : ''
  }
  return item
}

function update(next: Record<string, unknown>[]) {
  emit('update:modelValue', next)
}

function add() {
  update([...items.value, blankItem()])
}

function remove(index: number) {
  update(items.value.filter((_, i) => i !== index))
}

function move(index: number, delta: number) {
  const next = [...items.value]
  const target = index + delta
  if (target < 0 || target >= next.length) return
  const current = next[index]
  next[index] = next[target]
  next[target] = current
  update(next)
}

function setField(index: number, name: string, value: unknown) {
  update(items.value.map((item, i) => (i === index ? { ...item, [name]: value } : item)))
}
</script>

<template>
  <div class="array-control">
    <div v-if="!items.length" class="array-empty">暂无条目，点击下方按钮添加</div>
    <div v-for="(item, index) in items" :key="index" class="array-item">
      <div class="array-item-head">
        <span class="array-index">#{{ index + 1 }}</span>
        <div class="array-item-actions">
          <button type="button" class="btn btn-ghost btn-sm" :disabled="index === 0" @click="move(index, -1)">↑</button>
          <button
            type="button"
            class="btn btn-ghost btn-sm"
            :disabled="index === items.length - 1"
            @click="move(index, 1)"
          >
            ↓
          </button>
          <button type="button" class="btn btn-ghost btn-sm" @click="remove(index)">删除</button>
        </div>
      </div>
      <div class="array-item-fields">
        <FieldControl
          v-for="sub in field.sub_fields ?? []"
          :key="sub.name"
          :field="sub"
          :model-value="item[sub.name]"
          @update:model-value="setField(index, sub.name, $event)"
        />
      </div>
    </div>
    <button type="button" class="btn btn-outline btn-sm" @click="add">+ 添加一项</button>
  </div>
</template>
