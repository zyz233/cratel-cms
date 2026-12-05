<script setup lang="ts">
import { computed } from 'vue'
import type { FieldDef } from '../api/client'
import FieldControl from './FieldControl.vue'

const props = defineProps<{ field: FieldDef; modelValue: unknown }>()
const emit = defineEmits<{ 'update:modelValue': [value: unknown] }>()

const value = computed<Record<string, unknown>>(() => {
  const current = props.modelValue
  if (current && typeof current === 'object' && !Array.isArray(current)) {
    return current as Record<string, unknown>
  }
  return {}
})

function setValue(name: string, next: unknown) {
  emit('update:modelValue', { ...value.value, [name]: next })
}
</script>

<template>
  <div class="group-control">
    <FieldControl
      v-for="sub in field.sub_fields ?? []"
      :key="sub.name"
      :field="sub"
      :model-value="value[sub.name]"
      @update:model-value="setValue(sub.name, $event)"
    />
  </div>
</template>
