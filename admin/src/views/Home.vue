<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { api, type Doc } from '../api/client'
import { schema } from '../store'

const currentUser = ref<Doc | null>(null)
const isAdmin = computed(
  () => Array.isArray(currentUser.value?.roles) && currentUser.value.roles.includes('admin'),
)
const visibleCollections = computed(() =>
  (schema.value?.collections ?? []).filter((collection) => !collection.auth || isAdmin.value),
)

onMounted(async () => {
  try {
    currentUser.value = await api.me()
  } catch {
    // 路由守卫会处理未登录
  }
})
</script>

<template>
  <div class="page-head">
    <div>
      <h1 class="page-title">概览</h1>
      <p class="page-subtitle">从后端 schema 自动生成的管理后台</p>
    </div>
  </div>

  <div class="alert alert-info">
    当前展示集合与单例均由 <code>/api/_schema</code> 驱动；新增集合无需修改前端代码。
  </div>

  <div class="grid">
    <router-link
      v-for="collection in visibleCollections"
      :key="collection.slug"
      :to="`/collections/${collection.slug}`"
      class="card tile"
    >
      <span class="tile-arrow">→</span>
      <div class="tile-title">{{ collection.slug }}</div>
      <div class="tile-meta">{{ collection.fields.length }} 个字段</div>
      <div v-if="collection.auth" class="badge" style="margin-top: 10px">认证集合</div>
    </router-link>
  </div>

  <div v-if="!visibleCollections.length" class="card empty-state">
    <strong>暂无集合</strong>
    <span>在 Rust 配置中添加 Collection 后刷新即可看到。</span>
  </div>
</template>
