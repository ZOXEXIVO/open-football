(() => {
    const dialog = document.querySelector('#import-blocks');
    const form = dialog.querySelector('form');
    const file = form.querySelector('#block-file');
    const alert = form.querySelector('[role="alert"]');
    const cancel = form.querySelector('[type="button"]');
    const submit = form.querySelector('[type="submit"]');

    if (document.querySelector('.imported')) {
        history.replaceState(null, '', form.dataset.return);
    }

    document.querySelector('[aria-controls="import-blocks"]').addEventListener('click', () => {
        form.reset();
        alert.hidden = true;
        dialog.showModal();
    });
    cancel.addEventListener('click', () => dialog.close());
    dialog.addEventListener('cancel', event => {
        if (submit.disabled) event.preventDefault();
    });
    form.addEventListener('change', () => { alert.hidden = true; });

    function showError(message) {
        alert.textContent = message;
        alert.hidden = false;
    }

    form.addEventListener('submit', async event => {
        event.preventDefault();
        const upload = file.files[0];
        if (!upload || submit.disabled) return;
        if (upload.size > Number(file.dataset.maxBytes)) {
            showError(alert.dataset.size);
            return;
        }
        const url = new URL(form.action);
        url.searchParams.set('replace', form.elements.replace.checked);
        alert.hidden = true;
        for (const control of form.elements) control.disabled = true;
        try {
            const response = await fetch(url, {
                method: 'POST',
                headers: {'Content-Type': 'application/json', 'X-CSRF-Token': form.dataset.csrf},
                body: upload
            });
            if (response.status === 204) {
                location.assign(form.dataset.return + '&imported=true');
            } else if (response.status === 403) {
                location.reload();
            } else if (response.status === 413) {
                showError(alert.dataset.size);
            } else if (response.status === 400) {
                showError(await response.text());
            } else {
                showError(alert.dataset.error);
            }
        } catch {
            showError(alert.dataset.error);
        } finally {
            for (const control of form.elements) control.disabled = false;
        }
    });
})();
