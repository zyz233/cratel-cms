import { createRouter, createWebHashHistory } from 'vue-router'
import { api } from './api/client'
import Home from './views/Home.vue'
import Login from './views/Login.vue'
import CollectionList from './views/CollectionList.vue'
import DocumentEdit from './views/DocumentEdit.vue'
import GlobalEdit from './views/GlobalEdit.vue'
import MediaLibrary from './views/MediaLibrary.vue'
import SystemSettings from './views/SystemSettings.vue'
import AccountSettings from './views/AccountSettings.vue'

export const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    { path: '/', component: Home, meta: { requiresAuth: true } },
    { path: '/login', component: Login },
    { path: '/collections/:slug', component: CollectionList, meta: { requiresAuth: true } },
    {
      path: '/collections/:slug/new',
      component: DocumentEdit,
      meta: { requiresAuth: true },
    },
    {
      path: '/collections/:slug/:id',
      component: DocumentEdit,
      meta: { requiresAuth: true },
    },
    {
      path: '/globals/:slug',
      component: GlobalEdit,
      meta: { requiresAuth: true },
    },
    {
      path: '/media',
      component: MediaLibrary,
      meta: { requiresAuth: true },
    },
    {
      path: '/system',
      component: SystemSettings,
      meta: { requiresAuth: true },
    },
    {
      path: '/account',
      component: AccountSettings,
      meta: { requiresAuth: true },
    },
  ],
})

let authChecked = false
let authenticated = false

export function clearAuthState() {
  authChecked = false
  authenticated = false
}

export function markAuthenticated() {
  authChecked = true
  authenticated = true
}

router.beforeEach(async (to) => {
  if (!authChecked) {
    try {
      await api.me()
      authenticated = true
    } catch {
      authenticated = false
    }
    authChecked = true
  }
  if (to.meta.requiresAuth && !authenticated) {
    return { path: '/login', query: { redirect: to.fullPath } }
  }
  if (to.path === '/login' && authenticated) {
    return { path: '/' }
  }
  return true
})
