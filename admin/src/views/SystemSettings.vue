<script setup lang="ts">
import { schema } from '../store'
</script>

<template>
  <div class="page-head">
    <div>
      <h1 class="page-title">系统配置</h1>
      <p class="page-subtitle">系统概览 · 插件在后端代码中静态启用</p>
    </div>
  </div>

  <div class="grid">
    <div class="tile">
      <div class="tile-title">{{ schema?.collections.length ?? 0 }}</div>
      <div class="tile-meta">内容集合</div>
    </div>
    <div class="tile">
      <div class="tile-title">{{ schema?.globals.length ?? 0 }}</div>
      <div class="tile-meta">全局配置</div>
    </div>
    <div class="tile">
      <div class="tile-title">{{ schema?.blocks.length ?? 0 }}</div>
      <div class="tile-meta">区块类型</div>
    </div>
    <div class="tile">
      <div class="tile-title">{{ schema?.plugins.length ?? 0 }}</div>
      <div class="tile-meta">已启用插件</div>
    </div>
  </div>

  <div class="card card-body">
    <h2 class="section-title">已启用插件</h2>
    <div v-if="!schema?.plugins.length" class="empty-state">未启用任何插件</div>
    <div v-else class="plugin-list">
      <div v-for="plugin in schema.plugins" :key="plugin.slug" class="plugin-item">
        <div class="plugin-info">
          <div class="plugin-name">
            {{ plugin.label || plugin.slug }}
            <span class="plugin-slug">{{ plugin.slug }}</span>
          </div>
        </div>
      </div>
    </div>
    <p class="field-hint">插件在后端 <code>main.rs</code> 中通过 <code>.plugin(...)</code> 显式启用，修改后需重启服务。</p>
  </div>
</template>
