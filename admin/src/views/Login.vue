<script setup lang="ts">
import { ref } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { api, ApiError } from '../api/client'
import { loadSchema } from '../store'
import { markAuthenticated } from '../router'

const router = useRouter()
const route = useRoute()
const email = ref('')
const password = ref('')
const error = ref('')
const submitting = ref(false)

async function submit() {
  if (submitting.value) return
  submitting.value = true
  error.value = ''
  try {
    await api.login(email.value, password.value)
    markAuthenticated()
    await loadSchema()
    const redirect = typeof route.query.redirect === 'string' ? route.query.redirect : '/'
    await router.push(redirect)
  } catch (cause) {
    error.value = cause instanceof ApiError ? cause.message : '登录失败，请稍后重试'
  } finally {
    submitting.value = false
  }
}
</script>

<template>
  <form class="card login-card" @submit.prevent="submit">
    <h1>Cratel CMS</h1>
    <p>使用管理员账号登录内容后台</p>

    <div v-if="error" class="alert alert-error">{{ error }}</div>

    <div class="field-row">
      <label>邮箱/账户</label>
      <input v-model="email" type="text" autocomplete="username" placeholder="邮箱/账户" required />
    </div>
    <div class="field-row" style="margin-top: 16px">
      <label>密码</label>
      <input v-model="password" type="password" autocomplete="current-password" required />
    </div>

    <button class="btn btn-primary" type="submit" :disabled="submitting">
      {{ submitting ? '登录中…' : '登录' }}
    </button>
  </form>
</template>
