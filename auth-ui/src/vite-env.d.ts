/// <reference types="vite/client" />

interface ImportMetaEnv {
  /** Public Google OAuth client id. Never a client secret. */
  readonly VITE_GOOGLE_CLIENT_ID?: string;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}

/** Injected by Vite from package.json and release-metadata.json. */
declare const __APP_VERSION__: string;
declare const __SUPPORTED_API_CONTRACT__: string;
declare const __SOURCE_REVISION__: string;
