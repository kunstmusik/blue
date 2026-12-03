export interface ExternalTestRequest {
  commandLine: string;
  text: string;
  projectDir: string | null;
}

export interface ExternalTestResult {
  ok: boolean;
  output: string;
  error?: string;
}
