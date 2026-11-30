// Screen switch over the facade snapshot, plus toasts and dialogs.
import { Loader, Stack, Text } from '@mantine/core';
import { Screen } from '../app/view_model';
import { CharacterCreateScreen } from './characters/CharacterCreate';
import { CharacterSelect } from './characters/CharacterSelect';
import { useGameToasts } from './feedback/game_toasts';
import { LoginScreen } from './login/LoginScreen';
import { UiProvider } from './shell/ui_state';
import { WorldShell } from './shell/WorldShell';
import { useSnapshot } from './store/driver_context';
import { t } from '../app/i18n';

export function App() {
  const view = useSnapshot();
  useGameToasts(view);
  switch (view.screen) {
    case Screen.InWorld:
      return view.sheet ? (
        <UiProvider>
          <WorldShell sheet={view.sheet} play={view.play} />
        </UiProvider>
      ) : (
        <div className="xl-center">
          <Stack align="center">
            <Loader />
            <Text role="status">{t('正在读取角色数据……')}</Text>
          </Stack>
        </div>
      );
    case Screen.CharacterCreate:
      return view.create ? <CharacterCreateScreen create={view.create} status={view.status} /> : null;
    case Screen.CharacterSelect:
    case Screen.EnteringGame:
      return <CharacterSelect view={view} busy={view.screen === Screen.EnteringGame} />;
    default:
      return <LoginScreen view={view} busy={view.screen === Screen.Connecting} />;
  }
}
