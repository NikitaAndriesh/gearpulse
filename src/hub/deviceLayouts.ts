import type { HidppMouseInfo, UnifiedWirelessDevice } from "./types";
import { GAMEPAD_LAYOUTS } from "../gamepad/layouts.ts";

export type Section =
  | "headset"
  | "audio"
  | "voice"
  | "buttons"
  | "tracking"
  | "controls"
  | "lighting"
  | "triggers"
  | "calibration"
  | "mapping";
type Label = [string, string];
export interface Point {
  id: number;
  title: Label;
  // Sensor location and label centre in percentages of the original artwork.
  xy: [number, number, number, number];
  section: Section;
  hint?: Label;
}
export interface Angle { title: Label; image: string; points: Point[] }
export interface Layout { photo: string; matches: (name: string, id: string) => boolean; views: Angle[] }

export const thumb = -1;
const top: Angle = {
  title: ["Top", "Сверху"], image: "logitech-mx-master-3s-top",
  points: [
    { id: 80, title: ["Left click", "Левая кнопка"], xy: [46,24,21,16], section: "buttons" },
    { id: 81, title: ["Right click", "Правая кнопка"], xy: [64,25,86,16], section: "buttons" },
    { id: 82, title: ["Wheel click", "Нажатие колеса"], xy: [55,26,87,36], section: "buttons" },
    { id: 196, title: ["Mode shift", "Смена режима"], xy: [55,41,88,54], section: "buttons" },
  ],
};
const side: Angle = {
  title: ["Side", "Сбоку"], image: "logitech-mx-master-3s-side",
  points: [
    { id: thumb, title: ["Thumb wheel", "Боковое колесо"], xy: [49,41,42,22], section: "buttons" },
    { id: 86, title: ["Forward", "Вперёд"], xy: [47,49,21,66], section: "buttons" },
    { id: 83, title: ["Back", "Назад"], xy: [55,46,82,32], section: "buttons" },
    { id: 195, title: ["Gesture button", "Кнопка жестов"], xy: [58,66,75,80], section: "buttons" },
  ],
};
const bottom: Angle = {
  title: ["Bottom", "Снизу"], image: "logitech-mx-master-3s-bottom",
  points: [
    { id: -2, title: ["Easy-Switch", "Easy-Switch"], xy: [47,64,15,74], section: "tracking" },
    { id: -3, title: ["Sensor · DPI", "Сенсор · DPI"], xy: [47,49,88,49], section: "tracking" },
    { id: -4, title: ["Power", "Питание"], xy: [47,34,18,24], section: "tracking", hint: ["Physical switch on the base.", "Переключатель на дне мыши."] },
  ],
};
export const mousePoints = [top, side, bottom].flatMap(view => view.points);

export type Control = Pick<Point, "id" | "title" | "section"> & { target?: string };

// The diagram only has coordinates for known controls. Other controls reported
// by the mouse still belong in the assignment list, without made-up pins.
export function assignmentControls(mouse: Pick<HidppMouseInfo, "buttons" | "thumbWheelInvert">): Control[] {
  const ids = new Set(mouse.buttons.map(b => b.cid));
  if (mouse.thumbWheelInvert !== null) ids.add(thumb);
  const controls: Control[] = mousePoints.filter(point => ids.delete(point.id));
  for (const id of ids) {
    controls.push({ id, section: "buttons", title: [`Button ${id}`, `Кнопка ${id}`] });
  }
  return controls;
}

const cup: Angle = {
  title: ["Left earcup", "Левая чашка"], image: "logitech-pro-x-2-left",
  points: [
    { id: 1, title: ["Power & sleep", "Питание и сон"], xy: [61,73,86,59], section: "headset", hint: ["Physical switch. Adjust the sleep timer here.", "Выключатель на чашке. Таймер сна доступен в приложении."] },
    { id: 2, title: ["Volume wheel", "Колесо громкости"], xy: [59,78,89,74], section: "audio" },
    { id: 3, title: ["Mic mute", "Отключение микрофона"], xy: [54,84,80,91], section: "voice", hint: ["Red means hardware mute. Windows mute is separate.", "Красная метка означает аппаратное отключение. Windows управляет звуком отдельно."] },
    { id: 4, title: ["USB-C", "USB-C"], xy: [50,85,51,95], section: "headset", hint: ["Charging only. USB-C does not carry audio.", "Только зарядка. Звук по USB-C не передаётся."] },
    { id: 5, title: ["Microphone", "Микрофон"], xy: [29,81,11,83], section: "voice" },
    { id: 6, title: ["Bluetooth / LIGHTSPEED", "Bluetooth / LIGHTSPEED"], xy: [46,84,17,58], section: "headset", hint: ["Switch connections on the earcup.", "Режим связи переключается кнопкой на чашке."] },
    { id: 7, title: ["Equalizer", "Эквалайзер"], xy: [49,66,19,37], section: "headset" },
  ],
};

const layouts: Layout[] = [
  { photo: "logitech-mx-master-3s", matches: name => /^(logitech)?mxmaster3s(forbusiness|formac)?$/.test(name), views: [top, side, bottom] },
  { photo: "logitech-pro-x-2", matches: (name,id) => id === "0x046d:0x0af7" || /^(logitech)?g?prox2(lightspeed)?(wirelessgamingheadset)?$/.test(name), views: [cup] },
  ...GAMEPAD_LAYOUTS,
];

// Never use a user-editable alias to choose hardware capabilities or artwork.
export function deviceLayout(device: Pick<UnifiedWirelessDevice, "model" | "headsetId">): Layout | undefined {
  const name = device.model.toLowerCase().replace(/[^a-z0-9]/g, "");
  return layouts.find(layout => layout.matches(name, device.headsetId?.toLowerCase() ?? ""));
}
