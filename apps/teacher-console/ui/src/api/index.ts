import type { IClassGridBridge } from './bridge';
import { classGridApi as mockApi } from './mockAdapter';
import { isTauriDesktopRuntime, TauriClassGridAdapter } from './tauriAdapter';

export * from './bridge';
export * from './types';
export { isTauriDesktopRuntime };

/**
 * Unified commercial runtime bridge:
 * - Inside Tauri v2 Windows Desktop App -> invokes real Rust `TeacherController`.
 * - In standalone browser preview -> seamlessly falls back to `MockClassGridAdapter`.
 */
export const activeClassGridApi: IClassGridBridge = isTauriDesktopRuntime()
  ? new TauriClassGridAdapter()
  : mockApi;
