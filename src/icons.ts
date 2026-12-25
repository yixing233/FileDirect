const icons = {
  cloud: "M7 18h11a4 4 0 0 0 .3-8 6.5 6.5 0 0 0-12.7-1A4.6 4.6 0 0 0 7 18Z",
  code: "M7 7l-5 5 5 5m10-10 5 5-5 5M14 4l-4 16",
  download: "M12 3v12m-5-5 5 5 5-5M4 15v4q0 2 2 2h12q2 0 2-2v-4",
  desktop: "M4 4h16q2 0 2 2v9q0 2-2 2H4q-2 0-2-2V6q0-2 2-2M8 21h8m-4-4v4",
  box: "M3 7l9-5 9 5v10l-9 5-9-5zM3 7l9 5 9-5m-9 5v10M7.5 4.5l9 5",
  file: "M6 2h8l5 5v13q0 2-2 2H6q-2 0-2-2V4q0-2 2-2M13 2v6h6M8 12h7m-7 4h5",
  image:
    "M5 3h14q2 0 2 2v14q0 2-2 2H5q-2 0-2-2V5q0-2 2-2M3 17l5-5 4 4 5-6 4 5M10 8a1.5 1.5 0 1 1-3 0 1.5 1.5 0 0 1 3 0",
  video: "M4 5h10q2 0 2 2v10q0 2-2 2H4q-2 0-2-2V7q0-2 2-2M16 10l6-4v12l-6-4",
  audio: "M9 17V5l12-2v12M9 17a3.5 3 0 1 0 0 .1M21 15a3.5 3 0 1 0 0 .1",
  folder: "M3 6q0-2 2-2h5l2 2h7q2 0 2 2v10q0 2-2 2H5q-2 0-2-2zM3 9h18",
  right: "M4 12h16m-6-6 6 6-6 6",
  plus: "M5 12h14M12 5v14",
  close: "M6 6l12 12m0-12L6 18",
  eye: "M2 12Q12-4 22 12 12 28 2 12M15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0",
  history: "M3 5v5h5M3 10a9 9 0 1 1 1.2 7M12 7v5l4 2",
  edit: "M4 16L16 4Q19 1 21 5L8 19l-5 1zM14 6l4 4",
  sun: "M17 12a5 5 0 1 1-10 0 5 5 0 1 1 10 0M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5",
  moon: "M21 14A9 9 0 0 1 10 3a9.3 9.3 0 1 0 11 11",
  radio:
    "M9 8a5 5 0 0 0 0 8m6-8a5 5 0 0 1 0 8M6 5a9 9 0 0 0 0 14M18 5a9 9 0 0 1 0 14M13 12a1 1 0 1 0-2 0 1 1 0 0 0 2 0",
  chat: "M21 11q0 8-9 8l-3-.4L4 21l1-4Q2 15 2 11q0-8 10-8t9 8M8 11h.2m3.8 0h.2m3.8 0h.2",
  rules:
    "M4 6h4m4 0h8M4 12h10m4 0h2M4 18h3m4 0h9M12 6a2 2 0 1 1-4 0 2 2 0 1 1 4 0M18 12a2 2 0 1 1-4 0 2 2 0 1 1 4 0M11 18a2 2 0 1 1-4 0 2 2 0 1 1 4 0",
};
export const icon = (key: keyof typeof icons, s = 17) =>
  '<svg aria-hidden="true" width="' +
  s +
  '" height="' +
  s +
  '" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><path d="' +
  icons[key] +
  '"/></svg>';
export const folderPic = `<svg class="folder" width="56" height="52" viewBox="0 0 60 52" aria-hidden="true"><path fill="#2964d9" d="M2 11q0-6 6-6h14l6 6h23q5 0 5 5v25H2Z"/><rect x="7" y="14" width="44" height="22" rx="3" fill="#bedaff"/><rect x="7" y="17" width="43" height="22" rx="3" fill="white"/><path fill="#528ff0" d="M2 20h51q5 0 5 5l-2 17q-.5 5-6 5H9q-5 0-5.5-5Z"/><path stroke="white" d="M19 36h8l8-8h6m-5-5 5 5-5 5" stroke-width="3" fill="none" stroke-linecap="round" stroke-linejoin="round"/></svg>`;
