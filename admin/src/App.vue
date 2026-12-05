<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { api, type Doc } from './api/client'
import { loadSchema, schema, schemaError } from './store'
import { clearAuthState } from './router'

const route = useRoute()
const router = useRouter()
const user = ref<Doc | null>(null)
const ready = ref(false)
const userMenuOpen = ref(false)

const title = computed(() => {
  if (route.path === '/') return '概览'
  if (route.path === '/system') return '系统配置'
  if (route.path === '/account') return '修改密码'
  return 'Cratel CMS'
})

const isAdmin = computed(
  () => Array.isArray(user.value?.roles) && user.value.roles.includes('admin'),
)
const visibleCollections = computed(() =>
  (schema.value?.collections ?? []).filter((collection) => !collection.auth || isAdmin.value),
)

function closeUserMenu() {
  userMenuOpen.value = false
}

onMounted(async () => {
  document.addEventListener('click', closeUserMenu)
  await loadSchema()
  ready.value = true
  try {
    user.value = await api.me()
  } catch {
    // 登录页之外的 401 由路由守卫处理，这里仅忽略展示用信息失败。
  }
})

onUnmounted(() => {
  document.removeEventListener('click', closeUserMenu)
})

async function logout() {
  userMenuOpen.value = false
  try {
    await api.logout()
  } catch {
    // 即使网络失败，前端也清除认证状态
  }
  clearAuthState()
  await router.push('/login')
}
</script>

<template>
  <div v-if="route.path === '/login'" class="login-page">
    <router-view />
  </div>
  <div v-else-if="!ready" class="app-loading">正在加载后台配置…</div>
  <div v-else class="layout">
    <aside class="sidebar">
      <div class="brand"><span class="brand-dot"></span><span>Cratel CMS</span></div>
      <div class="nav-label">内容集合</div>
      <router-link
        v-for="collection in visibleCollections"
        :key="collection.slug"
        :to="collection.slug === 'media' ? '/media' : `/collections/${collection.slug}`"
        class="nav-item"
        :class="{
          active:
            collection.slug === 'media'
              ? route.path === '/media'
              : String(route.params.slug ?? '') === collection.slug,
        }"
      >
        <span class="label">{{ collection.label || collection.slug }}</span>
      </router-link>
      <div v-if="!visibleCollections.length" class="nav-empty">暂无集合</div>
      <template v-if="schema?.globals?.length">
        <div class="nav-label">全局配置</div>
        <router-link
          v-for="item in schema.globals"
          :key="item.slug"
          :to="`/globals/${item.slug}`"
          class="nav-item"
          :class="{ active: route.path === `/globals/${item.slug}` }"
        >
          <span class="label">{{ item.label || item.slug }}</span>
        </router-link>
      </template>
      <div class="nav-label">系统</div>
      <router-link to="/system" class="nav-item" :class="{ active: route.path === '/system' }">
        <span class="label">系统配置</span>
      </router-link>
    </aside>

    <div class="main">
      <header class="topbar">
        <div class="topbar-title">{{ title }}</div>
        <div class="topbar-user">
          <div class="user-menu">
            <button class="user-trigger" type="button" @click.stop="userMenuOpen = !userMenuOpen">
              {{ String(user?.email ?? "管理员") }} <span class="user-caret">▾</span>
            </button>
            <div v-if="userMenuOpen" class="user-menu-panel" @click.stop>
              <router-link to="/account" class="user-menu-item" @click="userMenuOpen = false">修改密码</router-link>
              <button class="user-menu-item user-menu-danger" type="button" @click="logout">退出登录</button>
            </div>
          </div>
        </div>
      </header>
      <main class="content">
        <div v-if="schemaError" class="alert alert-error">加载 schema 失败：{{ schemaError }}</div>
        <router-view />
      </main>
    </div>
  </div>
</template>
