import React, { useState } from 'react';
import LiveSpaceTab from './blue-live/LiveSpaceTab';
import LiveCodeTab from './blue-live/LiveCodeTab';

type BlueLiveTab = 'liveSpace' | 'liveCode';

const tabs: { id: BlueLiveTab; label: string }[] = [
  { id: 'liveSpace', label: 'Live Space' },
  { id: 'liveCode', label: 'Live Code' },
];

export default function BlueLivePanel({
  restoredTab,
}: {
  restoredTab?: unknown;
}): React.ReactElement {
  const [activeTab, setActiveTab] = useState<BlueLiveTab>(
    restoredTab === 'liveCode' ? 'liveCode' : 'liveSpace',
  );

  return (
    <div style={{ display: 'flex', flexDirection: 'column', height: '100%' }}>
      <div
        style={{
          display: 'flex',
          borderBottom: '1px solid var(--color-app-border)',
          background: 'var(--color-app-bg)',
        }}
      >
        {tabs.map((tab) => (
          <button
            key={tab.id}
            type="button"
            aria-pressed={activeTab === tab.id}
            onClick={() => setActiveTab(tab.id)}
            style={{
              padding: '6px 14px',
              border: 'none',
              background: activeTab === tab.id ? 'var(--color-app-surface-raised)' : undefined,
              color:
                activeTab === tab.id
                  ? 'var(--color-app-text-strong)'
                  : 'var(--color-app-text-muted)',
              cursor: 'pointer',
              fontSize: 'var(--text-role-body)',
              lineHeight: 'var(--text-role-body--line-height)',
              fontWeight: activeTab === tab.id ? 600 : 400,
              borderBottom:
                activeTab === tab.id
                  ? '2px solid var(--color-app-focus)'
                  : '2px solid var(--color-app-bg)',
            }}
          >
            {tab.label}
          </button>
        ))}
      </div>
      <div style={{ flex: 1, overflow: 'auto', padding: '8px' }}>
        {activeTab === 'liveSpace' && <LiveSpaceTab />}
        {activeTab === 'liveCode' && <LiveCodeTab />}
      </div>
    </div>
  );
}
