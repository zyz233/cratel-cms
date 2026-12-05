import type { Component } from 'vue'

/**
 * 轻量组件注册表，对应 Payload 的 admin.components 概念。
 * 可在 main.ts 或独立插件中注册自定义字段控件与区块渲染器，
 * 实现「自定义前端组件」扩展，无需修改 FieldControl / BlockEditor 本体。
 */

type FieldControlComponent = Component
type BlockRendererComponent = Component

const fieldControls = new Map<string, FieldControlComponent>()
const blockRenderers = new Map<string, BlockRendererComponent>()

/** 注册自定义字段控件，key 为 field_type（如 'color'、'blocks'）。 */
export function registerFieldControl(fieldType: string, component: FieldControlComponent): void {
  fieldControls.set(fieldType, component)
}

export function getFieldControl(fieldType: string): FieldControlComponent | undefined {
  return fieldControls.get(fieldType)
}

/** 注册自定义区块编辑器，key 为 block slug（如 'hero'）。 */
export function registerBlockRenderer(slug: string, component: BlockRendererComponent): void {
  blockRenderers.set(slug, component)
}

export function getBlockRenderer(slug: string): BlockRendererComponent | undefined {
  return blockRenderers.get(slug)
}

export function registeredFieldControls(): string[] {
  return [...fieldControls.keys()]
}

export function registeredBlockRenderers(): string[] {
  return [...blockRenderers.keys()]
}
