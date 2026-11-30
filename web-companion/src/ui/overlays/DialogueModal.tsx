// NPC 对话 as a modal: text, choice buttons, 继续 / 输入 / 取消 / 结束对话.
import { Button, Group, Modal, Stack, Text, TextInput } from '@mantine/core';
import { useState } from 'react';
import type { Dialogue } from '../../app/play_model';
import { useDriver } from '../store/driver_context';
import { t, tf } from '../../app/i18n';

/** Shown while the facade projects a dialogue. 结束对话 goes to the shared
 * Rust reply (a text line continues, which ends the source Talk; informational
 * text closes locally); the modal closes when the projection drops it. */
export function DialogueModal({ dialogue }: { readonly dialogue: Dialogue }) {
  const driver = useDriver();
  const [input, setInput] = useState('');
  const replying = dialogue.awaitingReply;
  const close = () => driver.dialogueClose();
  return (
    <Modal
      opened
      onClose={close}
      title={tf('对话 · ${dialogue.speaker}', [dialogue.speaker])}
      centered
      closeOnClickOutside={false}
      zIndex={250}
    >
      <Stack>
        <Text className="xl-pre">{dialogue.text}</Text>
        {replying && dialogue.wantsInput && (
          <form
            onSubmit={(event) => {
              event.preventDefault();
              driver.dialogueInput(input);
              setInput('');
            }}
          >
            <Group align="flex-end" wrap="nowrap">
              <TextInput
                className="xl-row-main"
                label={t("输入")}
                name="dialogue-input"
                value={input}
                onChange={(event) => setInput(event.currentTarget.value)}
              />
              <Button type="submit">{t('确定')}</Button>
            </Group>
          </form>
        )}
        {replying && dialogue.choices.length > 0 && (
          <Stack gap="xs">
            {dialogue.choices.map((choice, index) => (
              <Button key={`${index}-${choice}`} className="xl-choice" variant="light" justify="flex-start" onClick={() => driver.dialogueSay(index)}>
                {choice}
              </Button>
            ))}
          </Stack>
        )}
        <Group justify="flex-end" gap="xs">
          {replying && dialogue.choices.length === 0 && !dialogue.wantsInput && (
            <Button onClick={() => driver.dialogueSay(0)}>{t('继续')}</Button>
          )}
          {replying && dialogue.canCancel && (
            <Button variant="default" onClick={() => driver.dialogueCancel()}>
              {t('取消')}
            </Button>
          )}
          <Button variant="subtle" color="gray" onClick={close}>
            {t('结束对话')}
          </Button>
        </Group>
      </Stack>
    </Modal>
  );
}
