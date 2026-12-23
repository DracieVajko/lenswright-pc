"""Only absolute http(s) URLs may reach urllib."""
import pytest

from unified.http.url_guard import require_http_url


@pytest.mark.parametrize("url", [
    "http://127.0.0.1:8101/v1/models",
    "https://huggingface.co/org/model/resolve/main/x.bin",
])
def test_http_urls_pass(url):
    assert require_http_url(url) == url


@pytest.mark.parametrize("url", [
    "file:///C:/Windows/win.ini",
    "ftp://example.com/x",
    "C:/local/file.bin",
    "/etc/passwd",
    "javascript:alert(1)",
    "",
])
def test_non_http_urls_are_rejected(url):
    with pytest.raises(ValueError, match="http\\(s\\) URL"):
        require_http_url(url)


def test_file_can_be_allowed_explicitly():
    assert require_http_url("file:///tmp/x", allow_file=True) == "file:///tmp/x"
