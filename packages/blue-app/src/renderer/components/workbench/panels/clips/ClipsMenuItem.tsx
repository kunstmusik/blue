import { useId } from 'react';
import type { Item } from '@radix-ui/react-dropdown-menu';

export function ClipsMenuItem({
  as: MenuItem,
  label,
  disabledReason,
  onSelect,
}: {
  as: typeof Item;
  label: string;
  disabledReason?: string;
  onSelect: () => void;
}) {
  const reasonId = useId();
  return (
    <MenuItem
      className="editor-context-menu__item aria-disabled:cursor-default aria-disabled:text-app-text-muted"
      textValue={label}
      aria-label={label}
      aria-disabled={disabledReason ? true : undefined}
      aria-describedby={disabledReason ? reasonId : undefined}
      onSelect={(event) => {
        if (disabledReason) event.preventDefault();
        else onSelect();
      }}
    >
      <span>
        {label}
        {disabledReason && (
          <span id={reasonId} className="block text-role-callout text-app-text-soft">
            {disabledReason}
          </span>
        )}
      </span>
    </MenuItem>
  );
}
