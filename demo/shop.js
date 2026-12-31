function client() {
  const show = async (r) => { const d = await r.json(); document.querySelector('main').innerHTML = d.main; document.querySelector('header b').textContent = d.count; };
  document.addEventListener('click', async (e) => {
    const b = e.target.closest('[data-do]');
    const open = document.querySelector('.drop.open');
    if (open && (!b || b.dataset.do !== 'open')) open.classList.remove('open');
    if (!b) return;
    const { do: what, ...data } = b.dataset;
    if (what === 'open') { b.classList.toggle('open'); return; }
    if (what === 'pick') { const u = new URL(location.href); u.searchParams.set(data.k, data.v); history.replaceState(null, '', u); } else if (what === 'main' || what === 'forget') { const u = new URL(location.href); u.searchParams.delete('menu'); history.replaceState(null, '', u); }
    await show(await fetch(`/do/${what}?${new URLSearchParams({ at: location.pathname, q: location.search })}`, { method: 'POST', body: JSON.stringify({ ...data, code: document.querySelector('#code')?.value }) }));
  });
}
