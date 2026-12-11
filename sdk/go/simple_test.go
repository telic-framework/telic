package telic_test

import (
	"encoding/json"
	"os"
	"testing"

	telic "github.com/telic-framework/telic/sdk/go"
)

func TestMain(m *testing.M) {
	if telic.MaybeServeLocalBridge() {
		return
	}
	os.Exit(m.Run())
}

type simpleOrder struct {
	Item string `json:"item"`
}

type simpleQuote struct {
	Item       string `json:"item"`
	TotalCents int    `json:"total_cents"`
}

type simpleCharge struct {
	ChargeID   string `json:"charge_id"`
	TotalCents int    `json:"total_cents"`
}

func TestSimpleFlowPlanIDParityAndLocalAppReconcile(t *testing.T) {
	telicBin := os.Getenv("TELIC_BIN")
	if telicBin == "" {
		t.Skip("TELIC_BIN not set")
	}

	openSchema, err := telic.SchemaFromRaw(json.RawMessage(`{"type":"object"}`))
	if err != nil {
		t.Fatal(err)
	}
	engine := telic.CliEngine{Executable: telicBin}

	layer1 := telic.NewFlow("checkout", openSchema, openSchema).
		Component("pricing.quote", openSchema, openSchema, telic.ComponentOutputArtifactKind, map[string]string{}).
		EffectContract("billing.charge", openSchema, openSchema, telic.EffectProfileOnCommit(), map[string]string{}).
		Call("step.quote", "pricing.quote", telic.InputExpr(), "quote").
		Effect("step.charge", "billing.charge", telic.BindingExpr("quote"), "primary").
		Finish(telic.BindingExpr("quote"))

	flow, err := telic.NewSimpleFlow[simpleOrder, simpleQuote]("checkout")
	if err != nil {
		t.Fatal(err)
	}
	quote := telic.SimpleCall[simpleOrder, simpleQuote, simpleOrder, simpleQuote](
		flow, "step.quote", "pricing.quote", flow.InputExpr(), "quote",
	)
	telic.SimpleEffect[simpleOrder, simpleQuote, simpleQuote, simpleCharge](
		flow, "step.charge", "billing.charge", telic.EffectProfileOnCommit(), quote.Expr(), "primary",
	)
	layer3 := flow.FinishBinding(quote)

	plan1, err := engine.Seal(layer1)
	if err != nil {
		t.Fatalf("seal layer1: %v", err)
	}
	plan3, err := engine.Seal(layer3.Candidate)
	if err != nil {
		t.Fatalf("seal layer3: %v", err)
	}
	if plan3.PlanID != plan1.PlanID {
		t.Fatalf("plan_id mismatch: layer3=%s layer1=%s", plan3.PlanID, plan1.PlanID)
	}

	ledger := map[string]simpleCharge{}
	dropOnce := true
	reconciliations := 0

	app := telic.NewLocalApp(engine)
	telic.RegisterLocalComponent(app, "pricing.quote", func(in simpleOrder) (simpleQuote, error) {
		return simpleQuote{Item: in.Item, TotalCents: 4900}, nil
	})
	telic.RegisterLocalEffect(
		app,
		"billing.charge",
		func(in simpleQuote, intentID string) (telic.SimpleEffectOutcome[simpleCharge], error) {
			if _, ok := ledger[intentID]; !ok {
				ledger[intentID] = simpleCharge{ChargeID: "ch_go_1", TotalCents: in.TotalCents}
			}
			if dropOnce {
				dropOnce = false
				return telic.SimpleEffectOutcome[simpleCharge]{Outcome: telic.SimpleEffectUnknown}, nil
			}
			return telic.SimpleEffectOutcome[simpleCharge]{
				Outcome: telic.SimpleEffectApplied,
				Value:   ledger[intentID],
			}, nil
		},
		func(_ simpleQuote, intentID string) (telic.SimpleReconcileOutcome[simpleCharge], error) {
			reconciliations++
			if receipt, ok := ledger[intentID]; ok {
				return telic.SimpleReconcileOutcome[simpleCharge]{
					Resolution: telic.SimpleReconcileApplied,
					Value:      receipt,
				}, nil
			}
			return telic.SimpleReconcileOutcome[simpleCharge]{Resolution: telic.SimpleReconcileNotApplied}, nil
		},
	)

	out, err := telic.RunLocal(app, layer3, simpleOrder{Item: "pro-plan"}, "run:go-local-app")
	if err != nil {
		t.Fatalf("RunLocal failed: %v", err)
	}
	if out.Item != "pro-plan" || out.TotalCents != 4900 {
		t.Fatalf("unexpected output: %+v", out)
	}
	if len(ledger) != 1 || reconciliations != 1 {
		t.Fatalf("expected 1 charge and 1 reconciliation, got charges=%d reconciliations=%d", len(ledger), reconciliations)
	}
}

type goAttemptCtx struct {
	Attempt int `json:"attempt"`
}

type goProposal struct {
	Attempt int    `json:"attempt"`
	Patch   string `json:"patch"`
}

type goVerdict struct {
	Status         string            `json:"status"`
	Evidence       map[string]bool   `json:"evidence,omitempty"`
	Fingerprint    map[string]string `json:"fingerprint,omitempty"`
	Counterexample *goProposal       `json:"counterexample,omitempty"`
}

func TestSimpleVerifiedScopeConvergesWithZeroLeakedMutations(t *testing.T) {
	telicBin := os.Getenv("TELIC_BIN")
	if telicBin == "" {
		t.Skip("TELIC_BIN not set")
	}

	flow, err := telic.NewSimpleFlow[map[string]string, goProposal]("verified_release")
	if err != nil {
		t.Fatal(err)
	}
	verified := telic.SimpleVerifiedScope[map[string]string, goProposal, goProposal](
		flow,
		"scope.verify",
		3,
		"attempt_ctx",
		false,
		func(s *telic.SimpleRegionBuilder) telic.Region {
			return s.
				Call("step.propose", "agent.propose", telic.BindingExpr("attempt_ctx"), "proposal").
				Effect("step.publish", "release.publish", telic.EffectProfileOnCommit(), telic.BindingExpr("proposal"), "primary").
				Result(telic.BindingExpr("proposal"))
		},
		func(c *telic.SimpleRegionBuilder) telic.Region {
			return c.
				Call("step.check", "verifier.check", telic.InputExpr(), "verdict").
				Result(telic.BindingExpr("verdict"))
		},
		"verified",
	)
	candidate := flow.FinishBinding(verified)

	published := 0
	app := telic.NewLocalApp(telic.CliEngine{Executable: telicBin})
	telic.RegisterLocalComponent(app, "agent.propose", func(ctx goAttemptCtx) (goProposal, error) {
		patch := "flawed"
		if ctx.Attempt >= 2 {
			patch = "clean"
		}
		return goProposal{Attempt: ctx.Attempt, Patch: patch}, nil
	})
	type goCriterionEnvelope struct {
		Candidate goProposal `json:"candidate"`
		Attempt   int        `json:"attempt"`
	}
	telic.RegisterLocalComponent(app, "verifier.check", func(env goCriterionEnvelope) (goVerdict, error) {
		p := env.Candidate
		if p.Patch == "clean" {
			return goVerdict{Status: "satisfied", Evidence: map[string]bool{"checked": true}}, nil
		}
		cp := p
		return goVerdict{
			Status:         "violated",
			Fingerprint:    map[string]string{"law": "quality", "checkpoint": "check", "code": "flawed_patch"},
			Counterexample: &cp,
		}, nil
	})
	telic.RegisterLocalEffect(
		app,
		"release.publish",
		func(p goProposal, _ string) (telic.SimpleEffectOutcome[goProposal], error) {
			published++
			return telic.SimpleEffectOutcome[goProposal]{Outcome: telic.SimpleEffectApplied, Value: p}, nil
		},
		func(p goProposal, _ string) (telic.SimpleReconcileOutcome[goProposal], error) {
			return telic.SimpleReconcileOutcome[goProposal]{Resolution: telic.SimpleReconcileApplied, Value: p}, nil
		},
	)

	out, err := telic.RunLocal(app, candidate, map[string]string{}, "run:go-verified-scope")
	if err != nil {
		t.Fatalf("RunLocal verified scope failed: %v", err)
	}
	if out.Attempt != 2 || out.Patch != "clean" || published != 1 {
		t.Fatalf("unexpected convergence outcome: out=%+v published=%d", out, published)
	}
}
