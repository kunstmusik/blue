// Offline audio uses the unfiltered fixture set.
import { projectSuite } from './project-suite.mjs';
export const { cases: projectCases, verifyProjects } = projectSuite(() => true);
