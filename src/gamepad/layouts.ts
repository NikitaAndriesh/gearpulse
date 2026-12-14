import type { Angle, Layout } from "../hub/deviceLayouts.ts";

const manbaFront: Angle = {
  title: ["Front", "Спереди"],
  image: "gamepads/manba-one-front",
  points: [
    {
      id: 101,
      title: ["Left Stick", "Левый стик"],
      xy: [30.5, 40, 14, 24],
      section: "calibration",
      hint: ["Hall-effect stick. Adjust deadzone & curve on the 2\" screen or preview in Sticks.", "Стик на датчике Холла. Мёртвая зона и кривая на 2\" экране или в разделе «Стики»."],
    },
    {
      id: 102,
      title: ["2\" IPS Screen", "2\" IPS-экран"],
      xy: [50, 44, 50, 16],
      section: "mapping",
      hint: ["Hold Home 3s to configure M1–M4 paddles, deadzones, RGB & modes directly on the pad.", "Удерживайте Home 3 с для настройки M1–M4, стиков, RGB и режимов на экране геймпада."],
    },
    {
      id: 103,
      title: ["RGB Side Strips", "Боковая RGB-подсветка"],
      xy: [20.5, 52, 10, 62],
      section: "lighting",
      hint: ["Configured on the built-in screen (or KeyLinker BLE when active).", "Настраивается на встроенном экране (или через KeyLinker BLE)."],
    },
    {
      id: 104,
      title: ["Right Stick", "Правый стик"],
      xy: [60.8, 57.3, 86, 68],
      section: "calibration",
    },
    {
      id: 105,
      title: ["ABXY Face Buttons", "Кнопки ABXY"],
      xy: [69.5, 40, 88, 28],
      section: "controls",
    },
  ],
};

const manbaBack: Angle = {
  title: ["Back", "Сзади"],
  image: "gamepads/manba-one-back",
  points: [
    {
      id: 106,
      title: ["Trigger Locks", "Ограничители курков"],
      xy: [30, 31.5, 16, 18],
      section: "triggers",
      hint: ["Physical hair-trigger / full-travel switches.", "Аппаратные переключатели хода курков LT/RT."],
    },
    {
      id: 107,
      title: ["M1 / M3 Paddles", "Лепестки M1 / M3"],
      xy: [36.2, 46, 15, 52],
      section: "mapping",
      hint: ["Remap M1–M4 on the built-in 2\" screen (in XInput mode they emit mapped standard buttons).", "Назначение M1–M4 на 2\" экране (в XInput передают назначенные кнопки)."],
    },
    {
      id: 108,
      title: ["M2 / M4 Paddles", "Лепестки M2 / M4"],
      xy: [63.8, 46, 85, 52],
      section: "mapping",
    },
  ],
};

const dualsenseFront: Angle = {
  title: ["Front", "Спереди"],
  image: "gamepads/dualsense-front",
  points: [
    {
      id: 201,
      title: ["Touchpad & Lightbar", "Тачпад и световая панель"],
      xy: [50, 33, 50, 14],
      section: "lighting",
      hint: ["RGB lightbar & 2-finger capacitive touchpad.", "RGB-подсветка и 2-пальцевый тачпад."],
    },
    {
      id: 202,
      title: ["Left Stick", "Левый стик"],
      xy: [39.8, 54.3, 18, 72],
      section: "calibration",
    },
    {
      id: 203,
      title: ["Right Stick", "Правый стик"],
      xy: [60.2, 54.3, 82, 72],
      section: "calibration",
    },
    {
      id: 204,
      title: ["Player & Mute LEDs", "Индикаторы игроков и микрофона"],
      xy: [50, 56, 50, 82],
      section: "lighting",
    },
    {
      id: 205,
      title: ["L2 / R2 Bumpers", "Триггеры L2 / R2"],
      xy: [29, 23, 16, 20],
      section: "triggers",
    },
  ],
};

const dualsenseBack: Angle = {
  title: ["Back", "Сзади"],
  image: "gamepads/dualsense-back",
  points: [
    {
      id: 206,
      title: ["L2 Adaptive Trigger", "Адаптивный триггер L2"],
      xy: [28.6, 24.5, 16, 18],
      section: "triggers",
    },
    {
      id: 207,
      title: ["R2 Adaptive Trigger", "Адаптивный триггер R2"],
      xy: [71.4, 24.5, 84, 18],
      section: "triggers",
    },
  ],
};

const edgeFront: Angle = {
  title: ["Front", "Спереди"],
  image: "gamepads/dualsense-edge-front",
  points: [
    ...dualsenseFront.points,
    {
      id: 208,
      title: ["Fn-L / Fn-R Buttons", "Кнопки Fn-L / Fn-R"],
      xy: [39.8, 62.7, 22, 84],
      section: "mapping",
      hint: ["Live Fn-L / Fn-R state decoded from DualSense Edge HID report.", "Чтение состояния Fn-L / Fn-R из HID-отчёта DualSense Edge."],
    },
  ],
};

const edgeBack: Angle = {
  title: ["Back", "Сзади"],
  image: "gamepads/dualsense-edge-back",
  points: [
    ...dualsenseBack.points,
    {
      id: 209,
      title: ["Back Paddles (LB / RB)", "Задние лепестки"],
      xy: [38.5, 52, 16, 56],
      section: "mapping",
      hint: ["DualSense Edge back paddles read directly in HID.", "Задние лепестки DualSense Edge читаются по HID."],
    },
  ],
};

const ds4Front: Angle = {
  title: ["Front", "Спереди"],
  image: "gamepads/dualshock-4-front",
  points: dualsenseFront.points.slice(0, 4),
};

const ds4Back: Angle = {
  title: ["Back", "Сзади"],
  image: "gamepads/dualshock-4-back",
  points: [
    { id: 210, title: ["L2 Trigger", "Триггер L2"], xy: [28.6, 24.5, 16, 18], section: "triggers" },
    { id: 211, title: ["R2 Trigger", "Триггер R2"], xy: [71.4, 24.5, 84, 18], section: "triggers" },
  ],
};

const xboxFront: Angle = {
  title: ["Front", "Спереди"],
  image: "gamepads/xbox-series-front",
  points: [
    { id: 301, title: ["Left Stick", "Левый стик"], xy: [30.5, 40, 14, 24], section: "calibration" },
    { id: 302, title: ["Right Stick", "Правый стик"], xy: [60.8, 57.3, 86, 68], section: "calibration" },
    { id: 303, title: ["LT / RT Triggers", "Курки LT / RT"], xy: [30, 22, 16, 16], section: "triggers" },
    { id: 304, title: ["ABXY Buttons", "Кнопки ABXY"], xy: [69.5, 40, 88, 28], section: "controls" },
  ],
};

const xboxBack: Angle = {
  title: ["Back", "Сзади"],
  image: "gamepads/xbox-series-back",
  points: [
    { id: 305, title: ["LT Impulse Trigger", "Импульсный курок LT"], xy: [30, 24, 16, 18], section: "triggers" },
    { id: 306, title: ["RT Impulse Trigger", "Импульсный курок RT"], xy: [70, 24, 84, 18], section: "triggers" },
  ],
};

const eliteBack: Angle = {
  title: ["Back", "Сзади"],
  image: "gamepads/xbox-elite-2-back",
  points: [
    ...xboxBack.points,
    {
      id: 307,
      title: ["P1–P4 Paddles (Left)", "Лепестки P1–P4 (лев.)"],
      xy: [38, 46, 15, 54],
      section: "mapping",
      hint: ["Visible in Profile 0 (unmapped). Flash onboard profiles in Xbox Accessories.", "Видны в Profile 0. Встроенные профили шьются через Xbox Accessories."],
    },
    {
      id: 308,
      title: ["P1–P4 Paddles (Right)", "Лепестки P1–P4 (прав.)"],
      xy: [62, 46, 85, 54],
      section: "mapping",
    },
  ],
};

const switchProFront: Angle = {
  title: ["Front", "Спереди"],
  image: "gamepads/switch-pro-front",
  points: [
    { id: 401, title: ["Left Stick", "Левый стик"], xy: [30.5, 40, 14, 24], section: "calibration" },
    { id: 402, title: ["Right Stick", "Правый стик"], xy: [60.8, 57.3, 86, 68], section: "calibration" },
    { id: 403, title: ["Player LEDs", "Индикаторы игроков"], xy: [50, 62.6, 50, 82], section: "lighting" },
    { id: 404, title: ["6-Axis IMU", "6-осевой гироскоп"], xy: [50, 42, 50, 16], section: "controls" },
  ],
};

const switchProBack: Angle = {
  title: ["Back", "Сзади"],
  image: "gamepads/switch-pro-back",
  points: [
    { id: 405, title: ["ZL / ZR Triggers", "Курки ZL / ZR"], xy: [30, 24, 16, 18], section: "triggers" },
  ],
};

const genericFront: Angle = {
  title: ["Front", "Спереди"],
  image: "gamepads/generic-gamepad-front",
  points: xboxFront.points.map((p, idx) => ({ ...p, id: 501 + idx })),
};

const genericBack: Angle = {
  title: ["Back", "Сзади"],
  image: "gamepads/generic-gamepad-back",
  points: [{ id: 505, title: ["LT / RT Triggers", "Курки LT / RT"], xy: [30, 24, 16, 18], section: "triggers" }],
};

export const GAMEPAD_LAYOUTS: Layout[] = [
  {
    photo: "gamepads/manba-one",
    matches: (name) => /manbaone|mambaone/.test(name),
    views: [manbaFront, manbaBack],
  },
  {
    photo: "gamepads/dualsense-edge",
    matches: (name) => /dualsenseedge|0df2/.test(name),
    views: [edgeFront, edgeBack],
  },
  {
    photo: "gamepads/dualsense",
    matches: (name) => /dualsense/.test(name),
    views: [dualsenseFront, dualsenseBack],
  },
  {
    photo: "gamepads/dualshock-4",
    matches: (name) => /dualshock4|cuhzct/.test(name),
    views: [ds4Front, ds4Back],
  },
  {
    photo: "gamepads/xbox-elite-2",
    matches: (name) => /elite.*series2|elitewirelesscontroller/.test(name),
    views: [xboxFront, eliteBack],
  },
  {
    photo: "gamepads/xbox-360",
    matches: (name) => /xbox360/.test(name),
    views: [xboxFront, xboxBack],
  },
  {
    photo: "gamepads/xbox-series",
    matches: (name) => /xbox/.test(name),
    views: [xboxFront, xboxBack],
  },
  {
    photo: "gamepads/switch-pro",
    matches: (name) => /switchpro|nintendoswitchpro|switch2pro|joycon/.test(name),
    views: [switchProFront, switchProBack],
  },
  {
    photo: "gamepads/logitech-f310",
    matches: (name) => /f310|f710|logitechdualaction/.test(name),
    views: [genericFront, genericBack],
  },
  {
    photo: "gamepads/8bitdo-ultimate-2",
    matches: (name) => /8bitdoultimate2/.test(name),
    views: [genericFront, genericBack],
  },
  {
    photo: "gamepads/steam-deck",
    matches: (name) => /steamdeck/.test(name),
    views: [genericFront, genericBack],
  },
  {
    photo: "gamepads/generic-gamepad",
    matches: (name) => /thirdpartyxinput|controller|gamesir|8bitdo|flydigi|bigbigwon|easysmx|machenike|steamcontroller|steamdeck|gamepad/.test(name),
    views: [genericFront, genericBack],
  },
];
