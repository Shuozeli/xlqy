// One-line "name + button" form (添加好友, 邀请入队, 邀请入帮).
import { Button, Group, TextInput } from '@mantine/core';
import { useState } from 'react';

export function NameForm({
  label,
  button,
  name,
  onSubmit,
}: {
  readonly label: string;
  readonly button: string;
  readonly name: string;
  readonly onSubmit: (value: string) => void;
}) {
  const [value, setValue] = useState('');
  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        if (value.trim() === '') return;
        onSubmit(value.trim());
        setValue('');
      }}
    >
      <Group align="flex-end" gap="xs" wrap="nowrap">
        <TextInput
          className="xl-row-main"
          label={label}
          name={name}
          value={value}
          onChange={(event) => setValue(event.currentTarget.value)}
        />
        <Button type="submit">{button}</Button>
      </Group>
    </form>
  );
}
