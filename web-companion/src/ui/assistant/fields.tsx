// Small form fields for 挂机设置: text is committed to the facade on blur
// (the draft lives in Rust); numbers are committed when they are numbers.
import { Textarea, TextInput } from '@mantine/core';
import { useEffect, useRef, useState } from 'react';

function useDraft(value: string) {
  const [draft, setDraft] = useState(value);
  const editing = useRef(false);
  useEffect(() => {
    if (!editing.current) setDraft(value);
  }, [value]);
  return { draft, setDraft, editing };
}

export function CommitText({
  label,
  value,
  disabled,
  multiline,
  emptyWarning,
  onCommit,
}: {
  readonly label: string;
  readonly value: string;
  readonly disabled?: boolean;
  readonly multiline?: boolean;
  readonly emptyWarning?: string | undefined;
  readonly onCommit: (value: string) => void;
}) {
  const { draft, setDraft, editing } = useDraft(value);
  const common = {
    label,
    value: draft,
    disabled,
    onFocus: () => {
      editing.current = true;
    },
    onBlur: () => {
      editing.current = false;
      if (draft !== value) onCommit(draft);
    },
  };
  return multiline ? (
    <Textarea {...common} error={!draft.trim() ? emptyWarning : undefined} autosize minRows={3} maxRows={10} onChange={(event) => setDraft(event.currentTarget.value)} />
  ) : (
    <TextInput {...common} onChange={(event) => setDraft(event.currentTarget.value)} />
  );
}

export function IntField({
  label,
  value,
  min,
  max,
  suffix,
  disabled,
  onCommit,
  width,
}: {
  readonly label: string;
  readonly value: number;
  readonly min?: number;
  readonly max?: number;
  readonly suffix?: string;
  readonly disabled?: boolean;
  readonly width?: number;
  readonly onCommit: (value: number) => void;
}) {
  const { draft, setDraft, editing } = useDraft(String(value));
  const valid = (text: string) => /^\d+$/.test(text) && Number.isSafeInteger(Number(text))
    && Number(text) >= (min ?? 0) && Number(text) <= (max ?? 0xffff_ffff);
  return (
    <TextInput
      label={label}
      inputMode="numeric"
      value={draft}
      rightSection={suffix}
      disabled={disabled}
      error={draft !== '' && !valid(draft)}
      w={width ?? 110}
      onFocus={() => { editing.current = true; }}
      onBlur={() => {
        editing.current = false;
        setDraft(String(value));
      }}
      onChange={(event) => {
        const text = event.currentTarget.value;
        setDraft(text);
        if (valid(text)) onCommit(Number(text));
      }}
    />
  );
}
