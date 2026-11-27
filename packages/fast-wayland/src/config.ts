/** Manifesto do desktop (`fw.config.ts` da spec). */
export interface FwConfig {
  name: string;
  permissions?: {
    launch?: string[];
    power?: boolean;
    lock?: boolean;
  };
}

/** Validação de forma do manifesto (M2-07 fará allowlist no compositor). */
export function defineConfig(config: FwConfig): FwConfig {
  return config;
}
