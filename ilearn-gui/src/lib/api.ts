export interface User {
  id: string;
  username: string;
  realname: string;
  schoolId?: string | null;
  schoolName?: string | null;
}

export interface Term {
  id: string;
  year: string;
  num: string;
  name: string;
  selected?: string | null;
  startDate?: string | null;
  endDate?: string | null;
}

export interface Lesson {
  id: string;
  name?: string | null;
  courseId?: string | null;
  courseName?: string | null;
  teacherId?: string | null;
  teacherName?: string | null;
  className?: string | null;
  termId?: string | null;
  termYear?: string | null;
  term?: string | null;
  statusName?: string | null;
  cover?: string | null;
}

export interface VideoClass {
  videoClassId: string;
  videoName: string;
}

export interface RecordItem {
  id: string;
  resourceId: string;
  liveRecordName?: string | null;
  courseName?: string | null;
  teacherName?: string | null;
  buildingName?: string | null;
  roomName?: string | null;
  currentWeek?: string | null;
  currentDay?: string | null;
  currentDate?: string | null;
  section?: string | null;
  timeRange?: string | null;
  liveStatus?: string | null;
  videoPath?: string | null;
  videoClassMap?: VideoClass[];
}

export interface Video {
  id?: string | null;
  videoCode?: string | null;
  videoName?: string | null;
  videoPath?: string | null;
  videoSize?: string | null;
}

export interface VideoResource {
  resourceName?: string | null;
  phaseUrl?: string | null;
  videoList: Video[];
  teacherName?: string | null;
  roomName?: string | null;
  buildingName?: string | null;
  classNames?: string | null;
  classType?: number | null;
  resourceType?: number | null;
}

export interface QrStart {
  image: string;
}

export interface QrStatus {
  status: "pending" | "expired" | "scanned" | string;
  user?: User | null;
}

export interface PasswordStart {
  needSecondFactor: boolean;
  user?: User | null;
  captcha?: string | null;
}

export interface UpdateInfo {
  currentVersion: string;
  latestVersion: string;
  hasUpdate: boolean;
  url: string;
  name?: string | null;
  publishedAt?: string | null;
}

async function responseError(resp: Response): Promise<string> {
  const text = await resp.text().catch(() => "");
  if (text) {
    try {
      const data = JSON.parse(text) as { error?: unknown };
      if (typeof data.error === "string" && data.error) return data.error;
    } catch {
      /* not JSON */
    }
    return text.length > 300 ? `${text.slice(0, 300)}…` : text;
  }
  return `HTTP ${resp.status}`;
}

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  let resp: Response;
  try {
    resp = await fetch(path, { cache: "no-store", ...init });
  } catch (e) {
    throw new Error(`无法连接本地服务：${errorText(e)}`);
  }
  if (!resp.ok) throw new Error(await responseError(resp));

  const text = await resp.text();
  if (!text) return undefined as T;
  const contentType = resp.headers.get("content-type") ?? "";
  if (contentType.includes("application/json")) {
    return JSON.parse(text) as T;
  }
  return text as T;
}

function jsonBody(method: "POST", body?: unknown): RequestInit {
  if (body === undefined) return { method };
  return {
    method,
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body),
  };
}

function query(params: Record<string, string>): string {
  const search = new URLSearchParams(params);
  return `?${search.toString()}`;
}

export const api = {
  appVersion: () => request<string>("/api/version"),
  checkUpdate: () => request<UpdateInfo>("/api/check_update"),
  loadSession: () => request<User | null>("/api/load_session"),
  startQr: () => request<QrStart>("/api/start_qr", jsonBody("POST")),
  pollQr: () => request<QrStatus>("/api/poll_qr"),
  startPassword: (username: string, password: string) =>
    request<PasswordStart>(
      "/api/start_password",
      jsonBody("POST", { username, password }),
    ),
  refreshCaptcha: () =>
    request<string>("/api/refresh_captcha", jsonBody("POST")),
  requestWx: (captcha: string) =>
    request<string>("/api/request_wx", jsonBody("POST", { captcha })),
  submitWx: (captcha: string, wxCode: string) =>
    request<User>("/api/submit_wx", jsonBody("POST", { captcha, wxCode })),
  logout: () => request<void>("/api/logout", jsonBody("POST")),
  getTerms: () => request<Term[]>("/api/terms"),
  getLessons: (termYear: string, term: string) =>
    request<Lesson[]>("/api/lessons" + query({ termYear, term })),
  getRecords: (termId: string, lessonId: string) =>
    request<RecordItem[]>("/api/records" + query({ termId, lessonId })),
  getVideo: (resourceId: string) =>
    request<VideoResource>("/api/video" + query({ resourceId })),
  getSubtitle: (url: string) =>
    request<string>("/api/subtitle" + query({ url })),
};

export function errorText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  try {
    return JSON.stringify(e);
  } catch {
    return String(e);
  }
}

export function humanSize(s?: string | null): string {
  if (!s) return "";
  const n = Number(s);
  if (!Number.isFinite(n)) return s;
  if (n >= 1024 ** 3) return `${(n / 1024 ** 3).toFixed(2)} GB`;
  if (n >= 1024 ** 2) return `${(n / 1024 ** 2).toFixed(1)} MB`;
  return `${n} B`;
}
