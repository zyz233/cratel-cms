<script setup lang="ts">
import { schema } from '../store'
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
      v-for="collection in schema?.collections ?? []"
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

  <div v-if="!schema?.collections?.length" class="card empty-state">
    <strong>暂无集合</strong>
    <span>在 Rust 配置中添加 Collection 后刷新即可看到。</span>
  </div>
</template>
