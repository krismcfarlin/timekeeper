import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { validateTarget, assertOwnedStack } from '../scripts/deploy.mjs';

const valid = {profile:'timekeeper-test',region:'ca-central-1',account:'123456789012',stack:'timekeeper-sync-dev'};

test('deployment requires an explicit account/profile and Timekeeper-only stack',()=>{
  assert.doesNotThrow(()=>validateTarget(valid));
  for(const patch of [{profile:''},{account:''},{account:'123'},{stack:'tax-prod'},{region:'https://attacker.example'},{stack:'timekeeper-sync'}]) {
    assert.throws(()=>validateTarget({...valid,...patch}));
  }
});

test('existing stacks without Timekeeper ownership tags cannot be modified',()=>{
  assert.doesNotThrow(()=>assertOwnedStack(null));
  assert.doesNotThrow(()=>assertOwnedStack({Tags:[{Key:'Application',Value:'timekeeper-sync'}]}));
  assert.throws(()=>assertOwnedStack({Tags:[]}));
  assert.throws(()=>assertOwnedStack({Tags:[{Key:'Application',Value:'tax'}]}));
});

test('infrastructure uses a public Cognito client and retained encrypted data',()=>{
  const {Resources:r} = JSON.parse(readFileSync(new URL('../infra/template.json',import.meta.url),'utf8'));
  assert.equal(r.UserClient.Properties.GenerateSecret,false);
  assert.equal(r.UserClient.Properties.EnableTokenRevocation,true);
  assert.equal(r.Workspaces.Properties.BillingMode,'PAY_PER_REQUEST');
  assert.equal(r.Workspaces.Properties.DeletionProtectionEnabled,true);
  assert.equal(r.Workspaces.DeletionPolicy,'Retain');
  assert.equal(r.Workspaces.Properties.TimeToLiveSpecification.AttributeName,'expires_at');
  assert.equal(r.SyncUrl.Properties.AuthType,'NONE');
  assert.equal(r.InvokePermission.Properties.InvokedViaFunctionUrl,true);
  const statement=r.SyncRole.Properties.Policies[0].PolicyDocument.Statement[0];
  assert.deepEqual(statement.Resource,{'Fn::GetAtt':['Workspaces','Arn']});
  assert(!statement.Action.includes('dynamodb:Scan'));
});
