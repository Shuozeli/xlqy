// 创建角色: 门派 and 性别 as choice cards, 角色名称 with the shared byte limit.
// The name rule and archetype come from Rust; the server has the final say.
import { Button, Card, Group, Radio, Stack, Text, TextInput, Title } from '@mantine/core';
import type { CharacterCreate } from '../../app/view_model';
import { useDriver } from '../store/driver_context';
import { t, tf } from '../../app/i18n';

export function CharacterCreateScreen({ create, status }: { readonly create: CharacterCreate; readonly status: string }) {
  const driver = useDriver();
  const nameOk = create.nameBytes >= create.nameMinBytes && create.nameBytes <= create.nameMaxBytes;
  return (
    <div className="xl-center">
      <Card withBorder radius="lg" padding="lg" className="xl-narrow">
        <form
          onSubmit={(event) => {
            event.preventDefault();
            driver.submitCharacterCreate();
          }}
        >
          <Stack>
            <Title order={3}>{t('创建角色')}</Title>
            <Radio.Group
              label={t("门派")}
              name="profession"
              value={String(create.profession)}
              onChange={(value) => driver.chooseProfession(Number(value))}
            >
              <Stack gap="xs" mt={4}>
                {create.professions.map((choice) => (
                  <Card key={choice.value} withBorder radius="md" padding="xs">
                    <Radio value={String(choice.value)} label={choice.label} description={choice.description} />
                  </Card>
                ))}
              </Stack>
            </Radio.Group>
            <Radio.Group
              label={t("性别")}
              name="gender"
              value={String(create.gender)}
              onChange={(value) => driver.chooseGender(Number(value))}
            >
              <Group mt={4}>
                {create.genders.map((choice) => (
                  <Radio key={choice.value} value={String(choice.value)} label={choice.label} />
                ))}
              </Group>
            </Radio.Group>
            <TextInput
              label={t("角色名称")}
              name="character-name"
              description={tf('${create.nameMinBytes}–${create.nameMaxBytes} 字节，汉字算 2 字节；当前 ${create.nameBytes}', [create.nameMinBytes, create.nameMaxBytes, create.nameBytes])}
              value={create.name}
              error={create.name !== '' && !nameOk ? t('名字长度不符合要求') : undefined}
              onChange={(event) => driver.editCharacterName(event.currentTarget.value)}
            />
            <Text size="sm">{tf('将创建：${create.archetype}', [create.archetype])}</Text>
            <Group grow>
              <Button variant="default" onClick={() => driver.backToCharacterSelect()}>
                {t('取消')}
              </Button>
              <Button type="submit">{t('确定')}</Button>
            </Group>
            {status !== '' && (
              <Text size="sm" role="status" c="orange">
                {status}
              </Text>
            )}
          </Stack>
        </form>
      </Card>
    </div>
  );
}
