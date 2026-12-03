/// <reference types="vite/client" />

interface ImportMetaEnv {
  /** Account server for public profiles; production's when unset. */
  readonly VITE_SOCIAL_URL?: string;
}
