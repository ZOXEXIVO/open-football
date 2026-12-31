(() => {
    const panel = document.querySelector('#history');
    if (!panel) return;
    const list = panel.querySelector('.visits');
    const status = panel.querySelector('.history-status');
    const size = panel.querySelector('.history-size');
    const close = panel.querySelector('.history-close');
    let active;
    let request;

    function dismiss() {
        if (!active) return;
        request.abort();
        panel.close();
        active.setAttribute('aria-expanded', 'false');
        active.focus({preventScroll: true});
        active = null;
        list.replaceChildren();
    }

    function visit({path, at}) {
        const item = document.createElement('li');
        const time = document.createElement('time');
        const iso = new Date(at * 1000).toISOString();
        time.dateTime = iso;
        time.title = iso.slice(0, 10) + ' UTC';
        time.textContent = iso.slice(11, 19);
        const url = document.createElement('code');
        url.dir = 'ltr';
        url.textContent = path;
        item.append(url, time);
        return item;
    }

    async function showHistory(button) {
        const ip = button.dataset.ip;
        active = button;
        active.setAttribute('aria-expanded', 'true');
        panel.querySelector('#history-ip').textContent = ip;
        status.textContent = status.dataset.loading;
        size.textContent = '';
        request = new AbortController();
        const {signal} = request;
        panel.showModal();
        try {
            const response = await fetch('/monitoring/history/' + encodeURIComponent(ip), {signal});
            if (response.status === 401) {
                location.reload();
                return;
            }
            if (!response.ok) throw new Error();
            const pages = await response.json();
            if (signal.aborted) return;
            list.replaceChildren(...pages.map(visit));
            list.scrollTop = 0;
            status.textContent = pages.length ? '' : status.dataset.empty;
            size.textContent = pages.length;
        } catch {
            if (!signal.aborted) status.textContent = status.dataset.error;
        }
    }

    document.querySelector('.workspace table').addEventListener('click', event => {
        const row = event.target.closest('.client');
        if (!row || panel.open || event.target.closest('.action, a, form')) return;
        if (event.detail && window.getSelection()?.isCollapsed === false) return;
        showHistory(row.querySelector('.show-history'));
    });
    close.addEventListener('click', dismiss);
    panel.addEventListener('cancel', event => {
        event.preventDefault();
        dismiss();
    });
    panel.addEventListener('click', event => {
        if (event.target !== panel) return;
        const box = panel.getBoundingClientRect();
        if (event.clientX < box.left || event.clientX > box.right ||
            event.clientY < box.top || event.clientY > box.bottom) dismiss();
    });
})();
