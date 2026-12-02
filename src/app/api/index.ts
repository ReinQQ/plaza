import axios, {
  AxiosError,
  AxiosHeaders,
  type AxiosResponse,
  type InternalAxiosRequestConfig,
} from 'axios';
import { invokeApiProxy, isTauri } from '@app/bridge/desktop.ts';

const AUTH_TOKEN_KEY = 'auth_token';
const baseURL: string = import.meta.env.VITE_API_URL || 'https://api.plaza.one';
let isTokenRefreshing = false;

let bearerToken: string | null =
  typeof localStorage !== 'undefined' ? localStorage.getItem(AUTH_TOKEN_KEY) : null;

export const setApiToken = (token: string | null): void => {
  bearerToken = token;
  if (typeof localStorage === 'undefined') return;
  if (token) {
    localStorage.setItem(AUTH_TOKEN_KEY, token);
  } else {
    localStorage.removeItem(AUTH_TOKEN_KEY);
  }
};

export const hasApiToken = (): boolean => Boolean(bearerToken);

function serializeQuery(params: unknown): [string, string][] {
  if (!params || typeof params !== 'object') return [];
  const entries: [string, string][] = [];
  for (const [key, value] of Object.entries(params as Record<string, unknown>)) {
    if (value !== undefined && value !== null) {
      entries.push([key, String(value)]);
    }
  }
  return entries;
}

function parseBody(data: unknown): unknown {
  if (typeof data !== 'string') return data;
  try {
    return JSON.parse(data);
  } catch {
    return data;
  }
}

async function tauriAdapter(config: InternalAxiosRequestConfig): Promise<AxiosResponse> {
  const path = config.url ?? '';
  const method = (config.method ?? 'GET').toUpperCase();
  const query = serializeQuery(config.params);
  const body = parseBody(config.data);

  const proxyRes = await invokeApiProxy({
    method,
    path,
    query: query.length > 0 ? query : undefined,
    body,
    bearerToken,
  });

  const response: AxiosResponse = {
    data: proxyRes.data,
    status: proxyRes.status,
    statusText: String(proxyRes.status),
    headers: new AxiosHeaders({ 'content-type': 'application/json' }),
    config,
  };

  if (proxyRes.status >= 400) {
    throw new AxiosError(
      `Request failed with status code ${proxyRes.status}`,
      AxiosError.ERR_BAD_RESPONSE,
      config,
      null,
      response,
    );
  }

  return response;
}

const instance = axios.create({
  baseURL,
  withCredentials: !isTauri(),
  withXSRFToken: !isTauri(),
  adapter: isTauri() ? tauriAdapter : undefined,
});

instance.interceptors.request.use(config => {
  if (isTauri() && bearerToken) {
    config.headers.set('Authorization', `Bearer ${bearerToken}`);
  }
  return config;
});

instance.interceptors.response.use(
  response => response.data,
  err => interceptError(err),
);

async function interceptError(err: AxiosError): Promise<unknown> {
  if (!err.response || !err.config) {
    return Promise.reject(err);
  }

  const status = err.response.status;

  if (!isTauri() && status === 419 && err.config.url !== '/auth/csrf-cookie') {
    if (!isTokenRefreshing) {
      isTokenRefreshing = true;
      try {
        await instance.request({ url: '/auth/csrf-cookie' });
      } finally {
        isTokenRefreshing = false;
      }
    }
    return instance(err.config);
  }

  return Promise.reject(err);
}

export default {
  get: <T>(url: string, params?: Record<string, unknown>): Promise<T> =>
    instance.get(url, { params }) as Promise<T>,
  post: <T, D = unknown>(url: string, data?: D): Promise<T> =>
    instance.post(url, data) as Promise<T>,
  put: <T, D = unknown>(url: string, data?: D): Promise<T> => instance.put(url, data) as Promise<T>,
  delete: <T, D = unknown>(url: string, data?: D): Promise<T> =>
    instance.delete(url, { data }) as Promise<T>,
};
