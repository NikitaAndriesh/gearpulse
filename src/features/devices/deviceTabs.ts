import type { ControlSnapshot, WorkspaceTab } from "../../device/types";
import { isNoirKsnakeStatus } from "../../device/noir.ts";
import { cardAvailability } from "./cards/availability";
import { availableKeyboardWorkspaceTabs, availableWorkspaceTabs } from "./workspace-tabs";

export function tabsForDevice(snapshot: ControlSnapshot): readonly WorkspaceTab[] {
  const status = snapshot.status;
  const keyboard = snapshot.keyboard;
  const m484 = keyboard?.workspace.vendorStatus?.m484;
  const faultedM484 = keyboard?.faulted ? keyboard.workspace.m484FaultedStatus : undefined;
  return keyboard
    ? availableKeyboardWorkspaceTabs(keyboard.family, keyboard.workspace.vendorStatus?.logitech, m484?.configuration ?? faultedM484?.configuration,
        m484?.writable === true || faultedM484 !== undefined, m484?.writable === true || faultedM484 !== undefined)
    : availableWorkspaceTabs(status !== null, cardAvailability(snapshot), { hideLighting: isNoirKsnakeStatus(status) });
}
