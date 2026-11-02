/**
 * Host → UI events.
 *
 * Payload shapes come from the generated contract, so an event the Rust side
 * stops emitting (or renames) is a typecheck failure rather than a listener
 * that quietly never fires.
 */
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type { VaultChangedEvent, IndexProgress } from '@notebrowse/shared-types';

export const VAULT_CHANGED = 'vault:changed';
export const INDEX_PROGRESS = 'index:progress';
export const PREVIEW_EXTERNAL_LINK = 'preview:external-link';

export function onVaultChanged(handler: (event: VaultChangedEvent) => void): Promise<UnlistenFn> {
  return listen<VaultChangedEvent>(VAULT_CHANGED, (e) => {
    handler(e.payload);
  });
}

/** Await settings persistence before permitting the native window to close. */
export async function onSettingsClose(handler: () => Promise<void>): Promise<UnlistenFn> {
  const { getCurrentWindow } = await import('@tauri-apps/api/window');
  const stopQuit = await listen('settings:close', () => {
    void handler();
  });
  const stopClose = await getCurrentWindow().onCloseRequested(async (event) => {
    event.preventDefault();
    await handler();
  });
  return () => {
    stopQuit();
    stopClose();
  };
}

/** The host adds the vault id to the generated index-progress payload. */
export function onIndexProgress(
  handler: (event: IndexProgress & { vaultId: string }) => void,
): Promise<UnlistenFn> {
  return listen<IndexProgress & { vaultId: string }>(INDEX_PROGRESS, (event) =>
    handler(event.payload),
  );
}
