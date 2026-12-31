import * as Menu from "@radix-ui/react-dropdown-menu";
import { Check } from "lucide-react";
import type { ReactNode, Ref } from "react";
export function Choice({
  ref,
  label,
  children,
  value,
  options,
  change,
}: {
  ref?: Ref<HTMLButtonElement>;
  label: string;
  children: ReactNode;
  value: string;
  options: string[];
  change: (v: string) => void;
}) {
  return (
    <Menu.Root>
      <Menu.Trigger ref={ref} aria-label={label} title={label}>
        {children}
      </Menu.Trigger>
      <Menu.Portal>
        <Menu.Content className="menu" sideOffset={5} collisionPadding={8}>
          <Menu.Label>{label}</Menu.Label>
          <Menu.RadioGroup value={value} onValueChange={change}>
            {options.map((o) => (
              <Menu.RadioItem key={o} value={o}>
                {o}
                <Menu.ItemIndicator>
                  <Check />
                </Menu.ItemIndicator>
              </Menu.RadioItem>
            ))}
          </Menu.RadioGroup>
        </Menu.Content>
      </Menu.Portal>
    </Menu.Root>
  );
}
