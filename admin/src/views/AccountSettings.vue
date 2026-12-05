<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { api, ApiError, type Doc } from '../api/client'

const user = ref<Doc | null>(null)
const current = ref('')
const next = ref('')
const confirm = ref('')
const error = ref('')
const notice = ref('')
const saving = ref(false)

onMounted(async () => {
  try {
    user.value = await api.me()
  } catch {
    // 路由守卫会处理未登录，这里只影响邮箱展示
  }
})

async function submit() {
  if (saving.value) return
  error.value = ''
  notice.value = ''
  if (!current.value) {
    error.value = '请输入当前密码'
    return
  }
  if (next.value.length < 8) {
    error.value = '新密码至少 8 个字符'
    return
  }
  if (next.value !== confirm.value) {
    error.value = '两次输入的新密码不一致'
    return
  }
  saving.value = true
  try {
    await api.changePassword({ current_password: current.value, new_password: next.value })
    current.value = ''
    next.value = ''
    confirm.value = ''
    notice.value = '密码已修改。其他设备上的登录已失效，当前会话保留。'
  } catch (cause) {
    error.value = cause instanceof ApiError ? cause.message : '修改密码失败'
  } finally {
    saving.value = false
  }
}
</script>

<template>
  <div class="page-head">
    <div>
      <h1 class="page-title">账号设置</h1>
      <p class="page-subtitle">{{ String(user?.email ?? '') }}</p>
    </div>
  </div>

  <div v-if="error" class="alert alert-error">{{ error }}</div>
  <div v-if="notice" class="alert alert-info">{{ notice }}</div>

  <div class="card card-body" style="max-width: 680px">
    <h2 class="section-title">修改密码</h2>
    <p class="field-hint" style="margin-bottom: 18px">
      修改后其他设备上的登录会失效，当前浏览器保持登录。
    </p>
    <form class="field-list" @submit.prevent="submit">
      <div class="field-row">
        <label>当前密码</label>
        <input v-model="current" type="password" autocomplete="current-password" required />
      </div>
      <div class="field-row">
        <label>新密码</label>
        <input v-model="next" type="password" autocomplete="new-password" minlength="8" required />
        <div class="field-hint">至少 8 个字符。</div>
      </div>
      <div class="field-row">
        <label>确认新密码</label>
        <input v-model="confirm" type="password" autocomplete="new-password" minlength="8" required />
      </div>
      <div class="form-actions">
        <button class="btn btn-primary" type="submit" :disabled="saving">
          {{ saving ? '保存中…' : '修改密码' }}
        </button>
      </div>
    </form>
  </div>
</template>
