"""Resource budget: unknowns stay unknown, heavy jobs do not overlap."""
import pytest

from unified.runtime import resource_budget as rb


def test_diffusion_matches_existing_planner_estimate():
    est = rb.diffusion_estimate(2.0, pixels=1024 * 1024)
    assert est["weights_mb"] == 2048
    assert est["workspace_mb"] == 1258
    assert est["peak_mb"] == int(2.0 * 1024 * 1.3 + 1024 + 1258)
    assert est["confidence"] == "estimated"


def test_unknown_weights_stay_unknown():
    est = rb.diffusion_estimate(None, pixels=512 * 512)
    assert est["peak_mb"] is None
    assert est["confidence"] == "unknown"


def test_llm_without_kv_cache_is_unknown():
    est = rb.llm_estimate(4.0)
    assert est["peak_mb"] is None
    filled = rb.llm_estimate(4.0, kv_cache_mb=512, workspace_mb=256)
    assert filled["peak_mb"] == pytest.approx(4096 + 512 + 256)


def test_vlm_needs_vision_encoder_to_be_known():
    assert rb.vlm_estimate(2.0, kv_cache_mb=256, workspace_mb=128)["peak_mb"] is None
    est = rb.vlm_estimate(2.0, vision_encoder_mb=300, kv_cache_mb=256,
                          workspace_mb=128, image_tokens=729)
    assert est["peak_mb"] == pytest.approx(2048 + 256 + 128 + 300)
    assert est["image_tokens"] == 729


def test_audio_without_workspace_is_unknown():
    assert rb.audio_estimate(1.0)["peak_mb"] is None
    est = rb.audio_estimate(1.0, workspace_mb=200)
    assert est["peak_mb"] == pytest.approx(1024 + 200)


def test_budget_reports_unsafe_memory():
    result = rb.check_budget("pc", 4.0, None, 100.0, 16.0, None, 2.0)
    assert result["status"] == rb.UNSAFE_MEMORY


def test_budget_reports_insufficient_disk():
    result = rb.check_budget("pc", 32.0, 12.0, 2.0, 16.0, 8.0, 5.0)
    assert result["status"] == rb.INSUFFICIENT_DISK


def test_unknown_requirement_is_not_safe():
    result = rb.check_budget("pc", 32.0, 12.0, 100.0, None, None, 2.0)
    assert result["status"] == rb.UNKNOWN_REQUIREMENTS


def test_reservation_allows_one_heavy_job():
    manager = rb.ReservationManager()
    manager.acquire("job-1", "diffusion", 8.0, 4.0, owner="webui")
    with pytest.raises(rb.BudgetConflict) as exc:
        manager.acquire("job-2", "llm", 4.0, 0)
    assert exc.value.holder.job_id == "job-1"
    assert manager.status()["busy"] is True
    assert manager.release("job-1") is True
    assert manager.status()["busy"] is False


def test_release_wrong_job_is_rejected():
    manager = rb.ReservationManager()
    manager.acquire("job-1", "diffusion")
    assert manager.release("job-2") is False
    assert manager.status()["busy"] is True


def test_oom_failure_is_not_retried_automatically():
    manager = rb.ReservationManager()
    assert manager.should_retry("sig") is True
    manager.record_failure("sig", "oom")
    assert manager.should_retry("sig") is False
