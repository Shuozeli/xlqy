// 语言 / Language: the login page and the in-game 人物 page share it. In game
// the switch is immediate (the facade sends C2sSetLocale and the server
// re-sends its localized text); the choice is remembered per browser.
import { SegmentedControl } from '@mantine/core';
import { useDriver } from '../store/driver_context';
import { t } from '../../app/i18n';

export function LanguageSwitch({ disabled = false }: { readonly disabled?: boolean }) {
  const driver = useDriver();
  return (
    <SegmentedControl
      fullWidth
      size="xs"
      aria-label={t('语言')}
      name="locale"
      value={driver.locale}
      disabled={disabled}
      onChange={(value) => driver.setLocale(value)}
      data={[
        { value: 'zh', label: t('中文') },
        { value: 'en', label: 'English' },
      ]}
    />
  );
}
