// Confirmation and small input modals (replace window.confirm/prompt).
// `confirm` resolves true only when the player presses the confirm button.
import { Button, Group, Modal, Stack, Text, TextInput } from '@mantine/core';
import { createContext, useCallback, useContext, useMemo, useState, type ReactNode } from 'react';
import { t } from '../../app/i18n';

export interface ConfirmOptions {
  readonly title: string;
  readonly message?: ReactNode;
  readonly confirmLabel?: string;
  /** Red confirm button (irreversible: 丢弃, 开除, 离开…). */
  readonly danger?: boolean;
}

export interface PromptOptions {
  readonly title: string;
  readonly label: string;
  readonly initial?: string;
  readonly kind?: 'text' | 'number';
  readonly min?: number;
  readonly max?: number;
  readonly confirmLabel?: string;
}

export interface Dialogs {
  confirm(options: ConfirmOptions): Promise<boolean>;
  /** The entered text (trimmed, non-empty), or null when cancelled. */
  prompt(options: PromptOptions): Promise<string | null>;
}

type Pending =
  | { readonly kind: 'confirm'; readonly options: ConfirmOptions; readonly resolve: (ok: boolean) => void }
  | { readonly kind: 'prompt'; readonly options: PromptOptions; readonly resolve: (value: string | null) => void };

const DialogsContext = createContext<Dialogs | null>(null);

export function useDialogs(): Dialogs {
  const dialogs = useContext(DialogsContext);
  if (!dialogs) throw new Error('useDialogs outside DialogsProvider');
  return dialogs;
}

function PromptBody({ options, done }: { readonly options: PromptOptions; readonly done: (value: string | null) => void }) {
  const [value, setValue] = useState(options.initial ?? '');
  const trimmed = value.trim();
  const number = Number(trimmed);
  const valid = options.kind !== 'number' ? trimmed !== '' :
    /^\d+$/.test(trimmed) && Number.isSafeInteger(number)
    && number >= (options.min ?? 0) && number <= (options.max ?? 0xffff_ffff);
  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        if (valid) done(trimmed);
      }}
    >
      <Stack>
        <TextInput
          data-autofocus
          label={options.label}
          inputMode={options.kind === 'number' ? 'numeric' : 'text'}
          value={value}
          error={trimmed && !valid ? t('请输入有效的整数') : undefined}
          onChange={(event) => setValue(event.currentTarget.value)}
        />
        <Group justify="flex-end">
          <Button variant="default" onClick={() => done(null)}>
            {t('取消')}
          </Button>
          <Button type="submit" disabled={!valid}>
            {options.confirmLabel ?? t('确定')}
          </Button>
        </Group>
      </Stack>
    </form>
  );
}

export function DialogsProvider({ children }: { readonly children: ReactNode }) {
  const [pending, setPending] = useState<Pending | null>(null);
  const confirm = useCallback(
    (options: ConfirmOptions) => new Promise<boolean>((resolve) => setPending({ kind: 'confirm', options, resolve })),
    [],
  );
  const prompt = useCallback(
    (options: PromptOptions) => new Promise<string | null>((resolve) => setPending({ kind: 'prompt', options, resolve })),
    [],
  );
  const dialogs = useMemo(() => ({ confirm, prompt }), [confirm, prompt]);
  const finish = (result: boolean | string | null) => {
    if (!pending) return;
    setPending(null);
    if (pending.kind === 'confirm') pending.resolve(result === true);
    else pending.resolve(typeof result === 'string' ? result : null);
  };
  return (
    <DialogsContext value={dialogs}>
      {children}
      <Modal
        opened={pending !== null}
        onClose={() => finish(pending?.kind === 'confirm' ? false : null)}
        title={pending?.options.title}
        centered
        zIndex={400}
      >
        {pending?.kind === 'confirm' && (
          <Stack>
            {pending.options.message && <Text size="sm">{pending.options.message}</Text>}
            <Group justify="flex-end">
              <Button variant="default" onClick={() => finish(false)}>
                {t('取消')}
              </Button>
              <Button data-autofocus color={pending.options.danger ? 'red' : undefined} onClick={() => finish(true)}>
                {pending.options.confirmLabel ?? t('确定')}
              </Button>
            </Group>
          </Stack>
        )}
        {pending?.kind === 'prompt' && <PromptBody options={pending.options} done={finish} />}
      </Modal>
    </DialogsContext>
  );
}
