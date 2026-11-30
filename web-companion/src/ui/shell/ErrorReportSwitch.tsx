// 发送错误报告: the companion's counterpart of the game's 系统设置 option
// (default on, applied at once, remembered per browser).
import { Switch } from '@mantine/core';
import { useState } from 'react';
import { t } from '../../app/i18n';
import { browserErrorReportStore, setErrorReports, type ErrorReportStore } from '../../platform/error_reports';

export function ErrorReportSwitch({ store = browserErrorReportStore() }: { readonly store?: ErrorReportStore }) {
  const [on, setOn] = useState(() => store.load());
  return (
    <Switch
      size="sm"
      label={t('发送错误报告')}
      checked={on}
      onChange={(event) => {
        const next = event.currentTarget.checked;
        setOn(next);
        setErrorReports(store, next);
      }}
    />
  );
}
