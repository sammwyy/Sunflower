import { SunflowerWasm } from './pkg/sunflower_wasm.js';

let decompiler = null;
let loadedFiles = [];
let openTabs = []; // Array of { fqn, size, loc }
let activeTab = null; // String (FQN)
let sourceCache = {}; // FQN -> Source string
let isDecompilingAll = false;
let expandedFolders = new Set(); // Set of folder paths

async function loadWasm() {
    try {
        const { default: init } = await import('./pkg/sunflower_wasm.js');
        await init();
        decompiler = new SunflowerWasm();
        console.log('Sunflower WASM initialized successfully');
    } catch (error) {
        showError(`Failed to initialize WASM. Error: ${error.message}`);
    }
}

// --- UI Helpers ---

function showError(message) {
    const errorDiv = document.getElementById('error');
    errorDiv.textContent = message;
    errorDiv.style.display = 'block';
    setTimeout(() => { errorDiv.style.display = 'none'; }, 5000);
}

function updateStats() {
    const statsDiv = document.getElementById('stats');
    const classCount = decompiler.classNames().length;
    const resourceCount = decompiler.resourceNames().length;
    statsDiv.innerHTML = `
        <div class="stat-item">Classes: <span>${classCount}</span></div>
        <div class="stat-item">Resources: <span>${resourceCount}</span></div>
        <div class="stat-item">Files: <span>${loadedFiles.length}</span></div>
    `;
}

// --- View Management ---

function switchPane(paneId) {
    document.querySelectorAll('.sidebar-pane').forEach(p => p.classList.remove('active'));
    document.querySelectorAll('.activity-btn').forEach(b => b.classList.remove('active'));

    document.getElementById(`pane${paneId}`).classList.add('active');
    document.getElementById(`btn${paneId}`).classList.add('active');
}

document.getElementById('btnExplorer').addEventListener('click', () => switchPane('Explorer'));
document.getElementById('btnSearch').addEventListener('click', () => switchPane('Search'));

// --- Tabs Management ---

function openFile(id, isClass = true) {
    if (!openTabs.find(t => t.id === id)) {
        openTabs.push({ id, isClass });
    }
    setActiveTab(id);
}

function closeTab(id, event) {
    if (event) event.stopPropagation();
    const index = openTabs.findIndex(t => t.id === id);
    if (index === -1) return;

    openTabs.splice(index, 1);

    if (activeTab === id) {
        if (openTabs.length > 0) {
            setActiveTab(openTabs[Math.max(0, index - 1)].id);
        } else {
            setActiveTab(null);
        }
    } else {
        renderTabs();
    }
}

function setActiveTab(id) {
    activeTab = id;
    renderTabs();
    updateTreeActiveState();

    if (id) {
        const tab = openTabs.find(t => t.id === id);
        if (tab && !tab.isClass) {
            showResource(id);
        } else {
            showDecompiledSource(id);
        }
    } else {
        showEmptyState();
    }
}

function renderTabs() {
    const tabsBar = document.getElementById('tabsBar');
    tabsBar.innerHTML = '';

    openTabs.forEach(tabData => {
        const id = tabData.id;
        const isClass = tabData.isClass;
        const tab = document.createElement('div');
        tab.className = `tab ${activeTab === id ? 'active' : ''}`;

        const icon = document.createElement('span');
        icon.className = `tab-icon ${getFileIcon(id, isClass)}`;

        const label = document.createElement('span');
        const name = isClass ? id.split('.').pop() : id.split('/').pop();
        label.textContent = name;
        label.title = id;

        const closeBtn = document.createElement('span');
        closeBtn.className = 'tab-close';
        closeBtn.innerHTML = '&times;';
        closeBtn.addEventListener('click', (e) => closeTab(id, e));

        tab.appendChild(icon);
        tab.appendChild(label);
        tab.appendChild(closeBtn);
        tab.addEventListener('click', () => setActiveTab(id));

        tabsBar.appendChild(tab);
    });
}

// --- File Tree & Search Management ---

function buildTree(classes, resources, filterText = '') {
    const root = {};
    const filter = filterText.toLowerCase();

    classes.forEach(fqn => {
        if (filter && !fqn.toLowerCase().includes(filter)) return;
        const parts = fqn.split('.');
        let current = root;
        for (let i = 0; i < parts.length; i++) {
            const part = parts[i];
            const isLast = i === parts.length - 1;
            if (!current[part]) {
                current[part] = isLast ? { isFolder: false, isClass: true, id: fqn } : { isFolder: true, children: {} };
            }
            current = current[part].children || {};
        }
    });

    resources.forEach(path => {
        if (filter && !path.toLowerCase().includes(filter)) return;
        const parts = path.split('/');
        let current = root;
        for (let i = 0; i < parts.length; i++) {
            const part = parts[i];
            const isLast = i === parts.length - 1;
            if (!current[part]) {
                current[part] = isLast ? { isFolder: false, isClass: false, id: path } : { isFolder: true, children: {} };
            }
            current = current[part].children || {};
        }
    });

    return root;
}

function renderFileTree(filter = '') {
    const treeDiv = document.getElementById('fileTree');
    const classes = decompiler.classNames();
    const resources = decompiler.resourceNames();

    if (classes.length === 0 && resources.length === 0) {
        treeDiv.innerHTML = `
            <div class="empty-state-mini">
                <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M13 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9z"></path><polyline points="13 2 13 9 20 9"></polyline></svg>
                <span>No files loaded</span>
            </div>`;
        return;
    }

    const treeData = buildTree(classes, resources, filter);
    treeDiv.innerHTML = '';

    const ul = document.createElement('div');
    ul.className = 'tree-node';

    renderTreeNodes(treeData, ul, !!filter, '');
    if (ul.children.length === 0) {
        treeDiv.innerHTML = `
            <div class="empty-state-mini">
                <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="8"></circle><line x1="21" y1="21" x2="16.65" y2="16.65"></line></svg>
                <span>No matches found</span>
            </div>`;
    } else {
        treeDiv.appendChild(ul);
    }
}

function updateTreeActiveState() {
    document.querySelectorAll('.tree-item').forEach(el => {
        if (el.dataset.id === activeTab) {
            el.classList.add('active');
        } else {
            el.classList.remove('active');
        }
    });
}

function renderTreeNodes(nodes, container, isSearching = false, currentPath = '') {
    const sortedKeys = Object.keys(nodes).sort((a, b) => {
        if (nodes[a].isFolder && !nodes[b].isFolder) return -1;
        if (!nodes[a].isFolder && nodes[b].isFolder) return 1;
        return a.localeCompare(b);
    });

    sortedKeys.forEach(key => {
        const node = nodes[key];
        const itemPath = currentPath ? `${currentPath}/${key}` : key;
        const item = document.createElement('div');
        item.className = 'tree-item';
        item.dataset.id = node.id || '';
        if (!node.isFolder && node.id === activeTab) item.classList.add('active');

        const icon = document.createElement('span');
        icon.className = 'tree-icon';

        if (node.isFolder) {
            const isExpanded = isSearching || expandedFolders.has(itemPath);
            icon.classList.add(isExpanded ? 'icon-expanded' : 'icon-collapsed');
            
            const folderIcon = document.createElement('span');
            folderIcon.className = 'tree-icon icon-folder';

            const label = document.createElement('span');
            label.textContent = key;
            item.appendChild(icon);
            item.appendChild(folderIcon);
            item.appendChild(label);

            const childrenContainer = document.createElement('div');
            childrenContainer.className = 'tree-children';
            childrenContainer.style.display = isExpanded ? 'block' : 'none';

            item.addEventListener('click', (e) => {
                e.stopPropagation();
                const nowExpanded = childrenContainer.style.display === 'none';
                childrenContainer.style.display = nowExpanded ? 'block' : 'none';
                icon.className = `tree-icon ${nowExpanded ? 'icon-expanded' : 'icon-collapsed'}`;
                
                if (nowExpanded) {
                    expandedFolders.add(itemPath);
                } else {
                    expandedFolders.delete(itemPath);
                }
            });

            renderTreeNodes(node.children, childrenContainer, isSearching, itemPath);
            container.appendChild(item);
            container.appendChild(childrenContainer);
        } else {
            const fileIcon = document.createElement('span');
            fileIcon.className = `tree-icon ${getFileIcon(node.id, node.isClass)}`;
            
            const label = document.createElement('span');
            label.textContent = key;
            item.appendChild(fileIcon);
            item.appendChild(label);
            item.addEventListener('click', (e) => {
                e.stopPropagation();
                openFile(node.id, node.isClass);
            });
            container.appendChild(item);
        }
    });
}

function getFileIcon(id, isClass) {
    if (isClass) return 'icon-java';
    const ext = id.split('.').pop().toLowerCase();
    switch (ext) {
        case 'txt':
        case 'md':
        case 'mf':
            return 'icon-text';
        case 'json':
            return 'icon-json';
        case 'xml':
        case 'html':
            return 'icon-xml';
        case 'properties':
        case 'yml':
        case 'yaml':
        case 'config':
            return 'icon-config';
        case 'png':
        case 'jpg':
        case 'jpeg':
        case 'gif':
        case 'svg':
        case 'ico':
            return 'icon-image';
        case 'jar':
        case 'zip':
            return 'icon-archive';
        default:
            return 'icon-resource';
    }
}

// Tree Search Event
document.getElementById('treeSearch').addEventListener('input', (e) => {
    renderFileTree(e.target.value);
});

// --- Global Search & Content Analysis ---

async function decompileAll() {
    if (isDecompilingAll) return;
    const names = decompiler.classNames();
    if (names.length === 0) return;

    isDecompilingAll = true;
    const statusDiv = document.getElementById('loadingStatus');
    const progressSpan = document.getElementById('loadingProgress');
    statusDiv.style.display = 'block';

    for (let i = 0; i < names.length; i++) {
        const fqn = names[i];
        if (!sourceCache[fqn]) {
            try {
                sourceCache[fqn] = decompiler.decompile(fqn);
            } catch (e) {
                sourceCache[fqn] = `// Error decompiling ${fqn}\n${e.message}`;
            }
        }
        progressSpan.textContent = `${Math.round(((i + 1) / names.length) * 100)}%`;

        // Break for UI responsiveness
        if (i % 5 === 0) await new Promise(r => setTimeout(r, 0));
    }

    statusDiv.style.display = 'none';
    isDecompilingAll = false;
    performGlobalSearch();
}

function performGlobalSearch() {
    const query = document.getElementById('globalSearchInput').value.toLowerCase();
    const resultsDiv = document.getElementById('searchResults');

    if (!query) {
        resultsDiv.innerHTML = '<div class="empty-state-mini">Search in decompiled code</div>';
        return;
    }

    const results = [];
    Object.keys(sourceCache).forEach(fqn => {
        const source = sourceCache[fqn];
        if (source.toLowerCase().includes(query)) {
            const lines = source.split('\n');
            const firstMatchLine = lines.find(l => l.toLowerCase().includes(query)) || '';
            results.push({ fqn, match: firstMatchLine.trim() });
        }
    });

    resultsDiv.innerHTML = '';
    if (results.length === 0) {
        resultsDiv.innerHTML = '<div class="empty-state-mini">No matches found. Try Preload All if you haven\'t.</div>';
        return;
    }

    results.forEach(res => {
        const card = document.createElement('div');
        card.className = 'search-item';
        card.innerHTML = `
            <div class="search-item-header">${res.fqn.split('.').pop()}</div>
            <div class="search-match">${escapeHtml(res.match.substring(0, 100))}</div>
        `;
        card.addEventListener('click', () => openFile(res.fqn));
        resultsDiv.appendChild(card);
    });
}

document.getElementById('globalSearchInput').addEventListener('input', performGlobalSearch);
document.getElementById('decompileAllBtn').addEventListener('click', decompileAll);

// --- Editor Logic ---

function showDecompiledSource(fqn) {
    const outputDiv = document.getElementById('codeOutput');
    const pathDiv = document.getElementById('currentPath');
    const badgesDiv = document.getElementById('classBadges');

    const jarPath = fqn.replace(/\./g, '/') + '.class';
    pathDiv.textContent = jarPath;
    pathDiv.title = fqn; // Show FQN on hover
    badgesDiv.innerHTML = '';
    outputDiv.innerHTML = `<pre style="color: var(--text-secondary); opacity: 0.7; font-style: italic;">// Decompiling ${fqn}...</pre>`;

    setTimeout(() => {
        if (activeTab !== fqn) return;
        try {
            const source = sourceCache[fqn] || decompiler.decompile(fqn);
            sourceCache[fqn] = source;

            // Calculate stats
            const bytes = new TextEncoder().encode(source).length;
            const size = bytes > 1024 ? `${(bytes / 1024).toFixed(1)} KB` : `${bytes} B`;
            const loc = source.split('\n').length;

            badgesDiv.innerHTML = `
                <span class="badge">${size}</span>
                <span class="badge">${loc} LoC</span>
            `;

            renderCode(source, 'java');
        } catch (error) {
            outputDiv.innerHTML = `<pre style="color: var(--accent-pink);">// Error: ${escapeHtml(error.message)}</pre>`;
        }
    }, 20);
}

function showResource(path) {
    const outputDiv = document.getElementById('codeOutput');
    const pathDiv = document.getElementById('currentPath');
    const badgesDiv = document.getElementById('classBadges');

    pathDiv.textContent = path;
    badgesDiv.innerHTML = '';
    outputDiv.innerHTML = `<pre style="color: var(--text-secondary); opacity: 0.7; font-style: italic;">// Loading resource ${path}...</pre>`;

    setTimeout(() => {
        if (activeTab !== path) return;
        try {
            const bytes = decompiler.getResource(path);
            if (!bytes) throw new Error('Resource not found');

            const size = bytes.length > 1024 ? `${(bytes.length / 1024).toFixed(1)} KB` : `${bytes.length} B`;
            badgesDiv.innerHTML = `<span class="badge">${size}</span>`;

            // Try to decode as text
            try {
                const text = new TextDecoder('utf-8', { fatal: true }).decode(bytes);
                const ext = path.split('.').pop().toLowerCase();
                const langMap = { 'xml': 'xml', 'json': 'json', 'mf': 'yaml', 'properties': 'properties' };
                renderCode(text, langMap[ext] || 'clike');
            } catch (e) {
                // Binary file
                outputDiv.innerHTML = `
                    <div class="empty-state">
                        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5"><path d="M21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16z"></path></svg>
                        <p>Binary file content (${size})</p>
                        <button class="btn-primary" onclick="downloadResource('${path}')">Download</button>
                    </div>
                `;
            }
        } catch (error) {
            outputDiv.innerHTML = `<pre style="color: var(--accent-pink);">// Error: ${escapeHtml(error.message)}</pre>`;
        }
    }, 20);
}

function renderCode(source, language) {
    const outputDiv = document.getElementById('codeOutput');
    const codeEl = document.createElement('code');
    codeEl.className = `language-${language}`;
    codeEl.textContent = source;

    const preEl = document.createElement('pre');
    preEl.className = `language-${language}`;
    preEl.appendChild(codeEl);

    outputDiv.innerHTML = '';
    outputDiv.appendChild(preEl);

    if (window.Prism) Prism.highlightElement(codeEl);
}

window.downloadResource = (path) => {
    const bytes = decompiler.getResource(path);
    const blob = new Blob([bytes], { type: 'application/octet-stream' });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = path.split('/').pop();
    a.click();
    URL.revokeObjectURL(url);
};

function showEmptyState() {
    const outputDiv = document.getElementById('codeOutput');
    const pathDiv = document.getElementById('currentPath');
    const badgesDiv = document.getElementById('classBadges');
    pathDiv.textContent = 'Select a file';
    badgesDiv.innerHTML = '';
    outputDiv.innerHTML = `
        <div class="empty-state">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
                <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"></path>
                <polyline points="14 2 14 8 20 8"></polyline>
                <line x1="16" y1="13" x2="8" y2="13"></line>
                <line x1="16" y1="17" x2="8" y2="17"></line>
                <polyline points="10 9 9 9 8 9"></polyline>
            </svg>
            <p>Select a class from the explorer to view its decompiled source code</p>
        </div>
    `;
}

function escapeHtml(text) {
    const div = document.createElement('div');
    div.textContent = text;
    return div.innerHTML;
}

// --- Loading Logic ---

async function handleFileLoad(file) {
    return new Promise((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = (e) => {
            try {
                const bytes = new Uint8Array(e.target.result);
                if (file.name.endsWith('.jar')) {
                    const classNames = decompiler.loadJar(bytes);
                    resolve({ type: 'jar', count: classNames.length });
                } else if (file.name.endsWith('.class')) {
                    const className = decompiler.loadClass(bytes);
                    resolve({ type: 'class', name: className });
                } else {
                    reject(new Error('Unsupported file type'));
                }
            } catch (error) {
                reject(error);
            }
        };
        reader.onerror = () => reject(new Error('Failed to read file'));
        reader.readAsArrayBuffer(file);
    });
}

async function loadFiles(files) {
    if (!files || files.length === 0) return;
    sourceCache = {}; // Reset cache on new load

    for (const file of files) {
        try {
            await handleFileLoad(file);
            if (!loadedFiles.includes(file.name)) loadedFiles.push(file.name);
        } catch (error) {
            showError(`Error loading ${file.name}: ${error.message}`);
        }
    }

    updateStats();
    renderFileTree();
}

// --- Event Listeners ---

const fileInput = document.getElementById('fileInput');
const dropZone = document.getElementById('dropZone');

dropZone.addEventListener('click', () => fileInput.click());
fileInput.addEventListener('change', (e) => loadFiles(e.target.files));

dropZone.addEventListener('dragover', (e) => { e.preventDefault(); dropZone.style.borderColor = 'var(--accent-purple)'; });
dropZone.addEventListener('dragleave', () => { dropZone.style.borderColor = 'var(--border-color)'; });
dropZone.addEventListener('drop', (e) => {
    e.preventDefault();
    dropZone.style.borderColor = 'var(--border-color)';
    loadFiles(e.dataTransfer.files);
});

document.getElementById('downloadAll').addEventListener('click', async () => {
    if (!decompiler || decompiler.classNames().length === 0) {
        showError('No classes loaded');
        return;
    }
    try {
        const zipBytes = decompiler.decompileAllToZip();
        const blob = new Blob([zipBytes], { type: 'application/zip' });
        const url = URL.createObjectURL(blob);
        const a = document.createElement('a');
        a.href = url;
        a.download = 'decompiled.zip';
        a.click();
        URL.revokeObjectURL(url);
    } catch (error) {
        showError(`Error: ${error.message}`);
    }
});

document.getElementById('copyBtn').addEventListener('click', () => {
    const code = document.querySelector('#codeOutput code')?.textContent;
    if (code) {
        navigator.clipboard.writeText(code);
        const btn = document.getElementById('copyBtn');
        const oldText = btn.textContent;
        btn.textContent = 'Copied!';
        setTimeout(() => { btn.textContent = oldText; }, 2000);
    }
});

loadWasm();
