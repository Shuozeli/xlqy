// Enhance the static catalogue. Never change the game's exact-name keys.
(() => {
  const panel = document.querySelector('.harvest');
  const input = panel.querySelector('input');
  const kind = panel.querySelector('select');
  const status = panel.querySelector('[role="status"]');
  const more = panel.querySelector('[data-more]');
  const table = panel.querySelector('table');
  const rows = Array.from(table.querySelectorAll('tbody tr'));
  const page = 6;
  const search = rows.map(row => Array.from(row.children, cell => cell.textContent).join(' '));
  let expanded = false;
  function draw() {
    const words = input.value.trim().split(/\s+/);
    let n = 0;
    rows.forEach((row, i) => {
      const match = search[i].startsWith(kind.value) && words.every(word => search[i].includes(word));
      if (match) n++;
      row.hidden = !match || (!expanded && n > page);
    });
    table.hidden = !n;
    status.textContent = n ? '找到 ' + n + ' 个目标' : '没有匹配项。试试材料名中的一个字，或重置类型。';
    more.hidden = n <= page;
    more.textContent = expanded ? '收起' : '展开全部 ' + n + ' 个目标';
  }
  function filter() {
    expanded = false;
    draw();
  }
  function addCopy(parent, name, label, feedback) {
    const button = document.createElement('button');
    button.type = 'button';
    button.textContent = '复制';
    button.setAttribute('aria-label', '复制' + label);
    button.addEventListener('click', async () => {
      try {
        const text = Array.from(name.childNodes, node => node.nodeName === 'BR' ? '\n' : node.textContent).join('');
        await navigator.clipboard.writeText(text);
        feedback.textContent = '已复制' + label + '。';
      } catch {
        window.getSelection().selectAllChildren(name);
        feedback.textContent = '已选中，请手动复制。';
      }
    });
    parent.append(button);
  }
  for (const row of rows) {
    if (row.children[0].textContent.startsWith('剥取')) continue;
    const name = row.children[1].querySelector('strong');
    addCopy(row.children[1], name, '「' + name.textContent + '」', status);
  }
  for (const box of document.querySelectorAll('.guide-body blockquote.tip')) {
    const label = box.previousElementSibling?.querySelector('strong')?.textContent;
    if (label !== '采集过滤' && label !== '挖矿过滤') continue;
    const feedback = document.createElement('span');
    feedback.setAttribute('role', 'status');
    box.classList.add('harvest-example');
    addCopy(box, box.querySelector('p'), label + '名单', feedback);
    box.append(feedback);
  }
  input.addEventListener('input', filter);
  kind.addEventListener('change', filter);
  panel.querySelector('[data-clear]').addEventListener('click', () => {
    input.value = kind.value = '';
    filter();
    input.focus();
  });
  for (const example of panel.querySelectorAll('.harvest-examples button')) {
    example.addEventListener('click', () => {
      kind.value = '';
      input.value = example.textContent;
      filter();
    });
  }
  more.addEventListener('click', () => {
    expanded = !expanded;
    draw();
    if (!expanded) input.focus();
  });
  panel.querySelector('.harvest-tools').hidden = false;
  draw();
})();
