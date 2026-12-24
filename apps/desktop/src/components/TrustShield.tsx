import { useCallback, useEffect, useState } from 'react';
import * as DropdownMenu from '@radix-ui/react-dropdown-menu';
import { Shield, ShieldAlert, ShieldCheck } from 'lucide-react';
import type { TrustLevel, TrustScope } from '@notebrowse/shared-types';

import { Button } from '@/components/ui/Button';
import * as ipc from '@/ipc/commands';
import { describeError } from '@/ipc/error';
import { dirname } from '@/lib/paths';
import { toast } from '@/lib/toast';

interface Props {
  vaultId: string;
  path: string;
  /** Whether this note actually contains scripts, so the UI can say so. */
  hasScripts: boolean;
  onChanged: () => void;
}

const LEVELS: { level: TrustLevel; label: string; detail: string }[] = [
  { level: 'static', label: 'Static', detail: 'No scripts, no network. The default.' },
  { level: 'scripts', label: 'Scripts', detail: 'Scripts and forms run. Still no network.' },
  {
    level: 'scripts_and_network',
    label: 'Scripts + Network',
    detail: 'Scripts may also send data anywhere over https.',
  },
];

/**
 * The trust control.
 *
 * Trust is granted here and stored outside the vault, so this menu is the only
 * way a note can gain privileges. The wording is deliberately plain about what
 * each level allows — particularly the last one, which lets a note send the
 * text around it to a stranger.
 */
export function TrustShield({ vaultId, path, hasScripts, onChanged }: Props): React.JSX.Element {
  const [effective, setEffective] = useState<TrustLevel>('static');

  const refresh = useCallback(() => {
    ipc
      .trustState(vaultId, path)
      .then((state) => setEffective(state.effective))
      .catch(() => setEffective('static'));
  }, [vaultId, path]);

  useEffect(refresh, [refresh]);

  const grant = useCallback(
    async (level: TrustLevel, scope: TrustScope) => {
      try {
        // The host answers with the level that applies at the granted scope;
        // the shield shows the level for the note it is attached to, so the
        // authoritative refresh below is what updates the UI.
        await ipc.trustGrant(vaultId, scope, level);
        onChanged();
        refresh();
      } catch (error) {
        toast.error(describeError(error));
      }
    },
    [onChanged, refresh, vaultId],
  );

  const revokeAll = useCallback(async () => {
    try {
      await ipc.trustRevokeAll(vaultId);
      setEffective('static');
      onChanged();
      refresh();
      toast.success('Every trust grant for this vault was removed.');
    } catch (error) {
      toast.error(describeError(error));
    }
  }, [onChanged, refresh, vaultId]);

  const icon =
    effective === 'static' ? (
      <ShieldCheck size={14} aria-hidden />
    ) : effective === 'scripts' ? (
      <Shield size={14} aria-hidden />
    ) : (
      <ShieldAlert size={14} aria-hidden className="text-warning" />
    );

  const label = LEVELS.find((l) => l.level === effective)?.label ?? 'Static';

  return (
    <DropdownMenu.Root>
      <DropdownMenu.Trigger asChild>
        <Button
          variant="ghost"
          type="button"
          className="text-micro"
          title={
            hasScripts
              ? 'This note contains scripts. Choose what it is allowed to do.'
              : 'What this preview is allowed to do'
          }
        >
          {icon}
          {label}
          {hasScripts && effective === 'static' ? (
            <span className="bg-warning h-1.5 w-1.5 rounded-full" aria-label="contains scripts" />
          ) : null}
        </Button>
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content
          align="end"
          sideOffset={4}
          className="border-line bg-raised z-dialog w-72 rounded-nb border p-1 shadow-nb-lg"
        >
          <DropdownMenu.Label className="text-subtle px-2 py-1 text-micro">
            Allow this note to
          </DropdownMenu.Label>
          {LEVELS.map((option) => (
            <DropdownMenu.Sub key={option.level}>
              <DropdownMenu.SubTrigger className="hover:bg-hover data-[state=open]:bg-hover flex w-full flex-col items-start rounded-nb px-2 py-1.5 text-left text-ui nb-motion">
                <span className="font-medium">{option.label}</span>
                <span className="text-subtle text-micro">{option.detail}</span>
              </DropdownMenu.SubTrigger>
              <DropdownMenu.Portal>
                <DropdownMenu.SubContent className="border-line bg-raised z-dialog w-52 rounded-nb border p-1 shadow-nb-lg">
                  <DropdownMenu.Label className="text-subtle px-2 py-1 text-micro">
                    Apply to
                  </DropdownMenu.Label>
                  <DropdownMenu.Item
                    className="hover:bg-hover rounded-nb px-2 py-1 text-ui"
                    onSelect={() => void grant(option.level, { scope: 'file', path })}
                  >
                    This note
                  </DropdownMenu.Item>
                  <DropdownMenu.Item
                    className="hover:bg-hover rounded-nb px-2 py-1 text-ui"
                    onSelect={() =>
                      void grant(option.level, { scope: 'folder', path: dirname(path) })
                    }
                  >
                    This folder
                  </DropdownMenu.Item>
                  <DropdownMenu.Item
                    className="hover:bg-hover rounded-nb px-2 py-1 text-ui"
                    onSelect={() => void grant(option.level, { scope: 'vault' })}
                  >
                    The whole vault
                  </DropdownMenu.Item>
                </DropdownMenu.SubContent>
              </DropdownMenu.Portal>
            </DropdownMenu.Sub>
          ))}
          <DropdownMenu.Separator className="bg-line my-1 h-px" />
          <DropdownMenu.Item
            className="hover:bg-hover text-danger rounded-nb px-2 py-1.5 text-ui"
            onSelect={() => void revokeAll()}
          >
            Revoke everything in this vault
          </DropdownMenu.Item>
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
}
