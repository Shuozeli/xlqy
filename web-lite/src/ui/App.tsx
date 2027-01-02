import { ScreenView } from '../generated/facade/xlqy_web_facade.js';
import type { GameDriver } from '../app/driver';
import { useSnapshot } from './useSnapshot';
import { Login } from './pregame/Login';
import { CharacterSelect } from './pregame/CharacterSelect';
import { CharacterCreate } from './pregame/CharacterCreate';
import { Waiting } from './pregame/Waiting';
import { World } from './world/World';

export function App({ driver }: { driver: GameDriver }) {
  const { view } = useSnapshot(driver);
  switch (view.screen) {
    case ScreenView.Login:
      return <Login driver={driver} view={view} />;
    case ScreenView.Connecting:
      return <Waiting text={view.status || '连接服务器…'} onCancel={() => driver.cancelAutoLogin()} />;
    case ScreenView.CharacterSelect:
      return <CharacterSelect driver={driver} view={view} />;
    case ScreenView.CharacterCreate:
      return <CharacterCreate driver={driver} view={view} />;
    case ScreenView.EnteringGame:
      return <Waiting text={view.status || '进入游戏…'} onCancel={() => driver.cancelAutoLogin()} />;
    default:
      return <World driver={driver} />;
  }
}
