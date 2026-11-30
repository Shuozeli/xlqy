// 选择角色: tap a character card, then 进入游戏; 创建角色 when there is room.
import { Button, Card, Group, Radio, Stack, Text, Title } from '@mantine/core';
import type { AppSnapshot } from '../../app/view_model';
import { useDialogs } from '../feedback/dialogs';
import { useDriver } from '../store/driver_context';
import { t, tf } from '../../app/i18n';

export function CharacterSelect({ view, busy }: { readonly view: AppSnapshot; readonly busy: boolean }) {
  const driver = useDriver();
  const dialogs = useDialogs();
  const back = async () => {
    if (await dialogs.confirm({ title: t('返回登录'), message: t('断开连接并返回登录？'), confirmLabel: t('返回登录') })) driver.logout();
  };
  return (
    <div className="xl-center">
      <Card withBorder radius="lg" padding="lg" className="xl-narrow">
        <form
          onSubmit={(event) => {
            event.preventDefault();
            driver.enterGame();
          }}
        >
          <Stack>
            <div>
              <Title order={3}>{t('选择角色')}</Title>
              <Text size="sm" c="dimmed">
                {tf('账号：${view.account}', [view.account])}
              </Text>
            </div>
            {view.characters.length === 0 ? (
              <Text>{t('这个账号还没有角色。')}</Text>
            ) : (
              <Radio.Group
                name="character"
                value={String(view.selected)}
                onChange={(value) => driver.selectCharacter(Number(value))}
              >
                <Stack gap="xs">
                  {view.characters.map((character, index) => (
                    <Card key={character.name} withBorder radius="md" padding="sm" data-selected={view.selected === index || undefined}>
                      <Radio
                        value={String(index)}
                        disabled={busy}
                        label={tf('${character.name} · ${character.level}级 ${character.archetype}', [character.name, character.level, character.archetype])}
                        description={character.map}
                      />
                    </Card>
                  ))}
                </Stack>
              </Radio.Group>
            )}
            {view.characters.length > 0 && (
              <Button type="submit" loading={busy}>
                {t('进入游戏')}
              </Button>
            )}
            <Group grow>
              {view.canCreateCharacter && (
                <Button variant="light" name="create-character" disabled={busy} onClick={() => driver.openCharacterCreate()}>
                  {t('创建角色')}
                </Button>
              )}
              <Button variant="default" disabled={busy} onClick={back}>
                {t('返回登录')}
              </Button>
            </Group>
            {view.status !== '' && (
              <Text size="sm" role="status" c="dimmed">
                {view.status}
              </Text>
            )}
          </Stack>
        </form>
      </Card>
    </div>
  );
}
