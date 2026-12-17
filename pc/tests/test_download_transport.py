from unified.models.download_transport import transport_capabilities


def test_reports_http_and_xet_with_reasons():
    caps = transport_capabilities(largest_file_bytes=1024)
    assert set(caps) >= {"http", "xet", "auto_resolves_to", "partials_resumable"}
    assert caps["http"]["available"] is True
    assert isinstance(caps["xet"]["available"], bool)
    if not caps["xet"]["available"]:
        assert caps["xet"]["reason"]
    assert caps["auto_resolves_to"] in ("http", "xet")


def test_http_ceiling_is_reported_for_huge_files():
    from unified.models.download_transport import HTTP_MAX_FILE_BYTES

    caps = transport_capabilities(largest_file_bytes=HTTP_MAX_FILE_BYTES + 1)
    assert caps["http"]["available"] is False
    assert caps["http"]["reason"]


def test_route_reports_capabilities():
    from fastapi.testclient import TestClient
    import unified_server as us

    r = TestClient(us.app).get("/v1/models/transports")
    assert r.status_code == 200
    assert "http" in r.json() and "xet" in r.json()


def test_reason_is_plain_text_not_a_secret():
    caps = transport_capabilities()
    text = str(caps).lower()
    assert "hf_" not in text or "hf_xet" in text
    assert "bearer" not in text
