// Small form fields for 挂机设置: text is committed to the facade on blur
// (the draft lives in Rust); numbers are committed when they are numbers.
import { NumberInput, Textarea, TextInput } from '@mantine/core';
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
  return (
    <NumberInput
      label={label}
      value={value}
      min={min}
      max={max}
      suffix={suffix}
      disabled={disabled}
      allowDecimal={false}
      w={width ?? 110}
      onChange={(next) => {
        if (typeof next === 'number' && Number.isFinite(next)) onCommit(next);
      }}
    />
  );
}
