export interface FieldDef {
  name: string
  field_type: string
  label?: string | null
  required: boolean
  unique: boolean
  options: string[]
  relation?: string | null
  allowed_blocks?: string[]
  sub_fields?: FieldDef[]
  private: boolean
}

export interface BlockDef {
  slug: string
  label?: string | null
  icon?: string | null
  fields: FieldDef[]
}

export interface CollectionDef {
  slug: string
  label?: string | null
  fields: FieldDef[]
  timestamps: boolean
  use_as_title?: string | null
  auth: boolean
}

export interface GlobalDef {
  slug: string
  label?: string | null
  fields: FieldDef[]
}

export interface PluginDef {
  slug: string
  label?: string | null
}

export interface Schema {
  collections: CollectionDef[]
  globals: GlobalDef[]
  blocks: BlockDef[]
  plugins: PluginDef[]
}

export interface Doc {
  id: string
  createdAt?: string
  updatedAt?: string
  [key: string]: unknown
}

export interface ListResult {
  docs: Doc[]
  totalDocs: number
  limit: number
  page: number
  totalPages: number
  hasNextPage: boolean
}

export interface Version {
  versionId: string
  docId: string
  createdAt: string
  createdBy?: string
  [key: string]: unknown
}

export class ApiError extends Error {
  status: number
  code: string

  constructor(status: number, code: string, message: string) {
    super(message)
    this.status = status
    this.code = code
  }
}

export async function request<T>(path: string, init: RequestInit = {}): Promise<T> {
  const headers = new Headers(init.headers)
  headers.set('Content-Type', 'application/json')

  // 使用 HTTP-only cookie 认证（Payload session 风格）
  const response = await fetch(path, { ...init, headers, credentials: 'include' })
  if (response.status === 204) return undefined as T

  const body = await response.json().catch(() => ({}))
  if (!response.ok) {
    throw new ApiError(
      response.status,
      typeof body.error === 'string' ? body.error : 'ERROR',
      typeof body.message === 'string' ? body.message : response.statusText,
    )
  }
  return body as T
}

export const api = {
  schema: () => request<Schema>('/api/_schema'),
  login: (email: string, password: string) =>
    request<{ token: string; tokenType: string; user: Doc }>('/api/auth/login', {
      method: 'POST',
      body: JSON.stringify({ email, password }),
    }),
  me: () => request<Doc>('/api/auth/me'),
  changePassword: (input: {
    current_password?: string
    new_password: string
    user_id?: string
  }) =>
    request<{ ok: boolean }>('/api/auth/change-password', {
      method: 'POST',
      body: JSON.stringify(input),
    }),
  logout: () => request<void>('/api/auth/logout', { method: 'POST' }),
  list: (slug: string, params: URLSearchParams) =>
    request<ListResult>(`/api/${slug}?${params.toString()}`),
  get: (slug: string, id: string) => request<Doc>(`/api/${slug}/${id}`),
  create: (slug: string, data: Record<string, unknown>) =>
    request<Doc>(`/api/${slug}`, { method: 'POST', body: JSON.stringify(data) }),
  update: (slug: string, id: string, data: Record<string, unknown>) =>
    request<Doc>(`/api/${slug}/${id}`, { method: 'PATCH', body: JSON.stringify(data) }),
  remove: (slug: string, id: string) =>
    request<void>(`/api/${slug}/${id}`, { method: 'DELETE' }),
  upload: async (slug: string, file: File): Promise<Doc> => {
    const form = new FormData()
    form.append('file', file)
    const response = await fetch(`/api/${slug}/upload`, {
      method: 'POST',
      body: form,
      credentials: 'include',
    })
    const body = await response.json().catch(() => ({}))
    if (!response.ok) {
      throw new ApiError(
        response.status,
        typeof body.error === 'string' ? body.error : 'ERROR',
        typeof body.message === 'string' ? body.message : response.statusText,
      )
    }
    return body as Doc
  },
  saveDraft: (slug: string, id: string, data: Record<string, unknown>) =>
    request<Version>(`/api/${slug}/${id}?draft=true`, {
      method: 'PATCH',
      body: JSON.stringify(data),
    }),
  listVersions: (slug: string, id: string) =>
    request<{ versions: Version[] }>(`/api/${slug}/${id}/versions`),
  getVersion: (slug: string, id: string, versionId: string) =>
    request<Version>(`/api/${slug}/${id}?version=${versionId}`),
  publishVersion: (slug: string, id: string, versionId: string) =>
    request<Doc>(`/api/${slug}/${id}/versions/${versionId}/publish`, { method: 'POST' }),
  getGlobal: (slug: string) => request<Doc>(`/api/globals/${slug}`),
  updateGlobal: (slug: string, data: Record<string, unknown>) =>
    request<Doc>(`/api/globals/${slug}`, { method: 'PATCH', body: JSON.stringify(data) }),
}
