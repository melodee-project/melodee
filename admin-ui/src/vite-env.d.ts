/// <reference types="vite/client" />

interface ImportMetaEnv {
  readonly VITE_API_PROXY?: string;
  readonly VITE_AUTH_UI_BASE?: string;
  readonly VITE_ENVIRONMENT_LABEL?: string;
  readonly VITE_DASHBOARD_REFRESH_SECONDS?: string;
  readonly VITE_BASE_PATH?: string;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}

declare const __APP_VERSION__: string;
declare const __SUPPORTED_API_CONTRACT__: string;
declare const __SOURCE_REVISION__: string;
declare const __CONTRACT_SHA256__: string;
declare const __CONTRACT_VERSION__: string;
