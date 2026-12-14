// Repository target for GitHub issue forms & Discussions.
// GitHub repository that receives feedback issues.
// (matches the placeholder convention in src-tauri/tauri.release.conf.json).
export const GITHUB_REPO_OWNER = "NikitaAndriesh";
export const GITHUB_REPO_NAME = "gearpulse";
export const REPO = `${GITHUB_REPO_OWNER}/${GITHUB_REPO_NAME}`;

/** Safe browser/GitHub URL budget to avoid HTTP 414 / shell truncation. */
export const MAX_FEEDBACK_URL_LENGTH = 7000;

export function githubIssuesNewUrl(repo: string = REPO): string {
  return `https://github.com/${repo}/issues/new`;
}

export function githubDiscussionsUrl(repo: string = REPO): string {
  return `https://github.com/${repo}/discussions`;
}
