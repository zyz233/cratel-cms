<script setup lang="ts">
import { computed } from 'vue'
import type { FieldDef } from '../api/client'
import { getFieldControl, getBlockRenderer } from './registry'
import BlockEditor from './BlockEditor.vue'
import ArrayControl from './ArrayControl.vue'
import GroupControl from './GroupControl.vue'
import RelationControl from './RelationControl.vue'
import RichTextControl from './RichTextControl.vue'

const props = defineProps<{ field: FieldDef; modelValue: unknown }>()

const customControl = computed(() => getFieldControl(props.field.field_type))
const customBlockEditor = computed(() =>
  props.field.field_type === 'blocks' ? getBlockRenderer('__blocks_editor__') : undefined,
)
const emit = defineEmits<{ 'update:modelValue': [value: unknown] }>()

function update(value: unknown) {
  emit('update:modelValue', value)
}

function asString(): string {
  const value = props.modelValue
  return value === null || value === undefined ? '' : String(value)
}

function asJson(): string {
  const value = props.modelValue
  return value === null || value === undefined ? '' : JSON.stringify(value, null, 2)
}

function onNumberInput(event: Event) {
  const raw = (event.target as HTMLInputElement).value
  update(raw === '' ? null : Number(raw))
}

function onJsonInput(event: Event) {
  const raw = (event.target as HTMLTextAreaElement).value
  if (!raw.trim()) {
    update(null)
    return
  }
  try {
    update(JSON.parse(raw))
  } catch {
    // 输入尚未构成合法 JSON，保留上一次的有效值。
  }
}

const supportsControl = [
  'text', 'textarea', 'number', 'boolean', 'date', 'select', 'rich_text', 'json', 'blocks',
  'array', 'group', 'relationship', 'upload',
].includes(props.field.field_type)
</script>

<template>
  <div class="field-row">
    <label>
      {{ field.label ?? field.name }}<span v-if="field.required" class="required-mark">*</span>
    </label>

    <component
      v-if="customControl"
      :is="customControl"
      :field="field"
      :model-value="modelValue"
      @update:model-value="update($event)"
    />

    <component
      v-else-if="customBlockEditor"
      :is="customBlockEditor"
      :field="field"
      :model-value="modelValue"
      @update:model-value="update($event)"
    />

    <BlockEditor
      v-else-if="field.field_type === 'blocks'"
      :field="field"
      :model-value="modelValue"
      @update:model-value="update($event)"
    />

    <ArrayControl
      v-else-if="field.field_type === 'array'"
      :field="field"
      :model-value="modelValue"
      @update:model-value="update($event)"
    />

    <GroupControl
      v-else-if="field.field_type === 'group'"
      :field="field"
      :model-value="modelValue"
      @update:model-value="update($event)"
    />

    <RelationControl
      v-else-if="field.field_type === 'relationship' || field.field_type === 'upload'"
      :field="field"
      :model-value="modelValue"
      @update:model-value="update($event)"
    />

    <input
      v-else-if="field.field_type === 'text'"
      type="text"
      :value="asString()"
      @input="update(($event.target as HTMLInputElement).value)"
    />

    <RichTextControl
      v-else-if="field.field_type === 'rich_text'"
      :field="field"
      :model-value="modelValue"
      @update:model-value="update($event)"
    />

    <textarea
      v-else-if="field.field_type === 'textarea'"
      :value="asString()"
      rows="7"
      @input="update(($event.target as HTMLTextAreaElement).value)"
    />

    <input
      v-else-if="field.field_type === 'number'"
      type="number"
      :value="props.modelValue === null || props.modelValue === undefined ? '' : String(props.modelValue)"
      @input="onNumberInput"
    />

    <div v-else-if="field.field_type === 'boolean'" class="checkbox-row">
      <input
        type="checkbox"
        :checked="props.modelValue === true"
        @change="update(($event.target as HTMLInputElement).checked)"
      />
      <span>{{ props.modelValue === true ? '是' : '否' }}</span>
    </div>

    <input
      v-else-if="field.field_type === 'date'"
      type="date"
      :value="asString()"
      @input="update(($event.target as HTMLInputElement).value)"
    />

    <select
      v-else-if="field.field_type === 'select'"
      :value="asString()"
      @change="update(($event.target as HTMLSelectElement).value)"
    >
      <option value="">请选择</option>
      <option v-for="option in field.options" :key="option" :value="option">{{ option }}</option>
    </select>

    <textarea
      v-else-if="field.field_type === 'json'"
      :value="asJson()"
      rows="6"
      spellcheck="false"
      @input="onJsonInput"
    />

    <template v-else>
      <input
        type="text"
        :value="asString()"
        @input="update(($event.target as HTMLInputElement).value)"
      />
      <div class="field-hint">{{ field.field_type }} 类型暂以纯文本编辑</div>
    </template>

    <div v-if="!supportsControl && field.relation" class="field-hint">
      关联集合：{{ field.relation }}
    </div>
    <div v-if="field.private" class="field-hint">私有字段：仅写入，不会在响应中显示</div>
  </div>
</template>
