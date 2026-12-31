// SPDX-License-Identifier: GPL-3.0-or-later
// Mount the historical panel from a fixed study fixture without a preload.
export function information(xml, name) {
  return `
import React from 'react';
import {createRoot} from 'react-dom/client';
import '@fontsource/roboto/400.css';
import '@fontsource/roboto/500.css';
import '@fontsource/roboto/700.css';
import './styles/index.css';
import {readProjectXml} from '@blue/data';
import {createProjectEditorSnapshot} from '../shared/project-editor';
import {useProjectStore} from './stores/project-store';
import ProjectPropertiesPanel from './components/workbench/panels/ProjectPropertiesPanel';
const project = readProjectXml(${JSON.stringify(xml)});
if (!project.ok) throw new Error(JSON.stringify(project));
const snapshot = createProjectEditorSnapshot(project.value,${JSON.stringify(name)},23,'study');
useProjectStore.getState().setProjectInfo(snapshot);
createRoot(document.getElementById('root')).render(<div style={{height:'100vh'}}><ProjectPropertiesPanel/></div>);
`;
}
