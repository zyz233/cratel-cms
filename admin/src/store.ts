import { ref } from 'vue'
import { api, type Schema } from './api/client'

export const schema = ref<Schema | null>(null)
export const schemaError = ref('')

export async function loadSchema(): Promise<void> {
  try {
    schema.value = await api.schema()
    schemaError.value = ''
  } catch (error) {
    schemaError.value = error instanceof Error ? error.message : String(error)
  }
}
