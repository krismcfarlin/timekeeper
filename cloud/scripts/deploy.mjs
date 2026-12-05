import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const root=resolve(dirname(fileURLToPath(import.meta.url)),'..');

export function validateTarget({profile,region,account,stack}) {
  if(!profile || !/^[a-zA-Z0-9_.-]+$/.test(profile) || !/^[a-z]{2}-[a-z]+-\d+$/.test(region ?? '') || !/^\d{12}$/.test(account ?? '') || !/^timekeeper-sync-(dev|prod)(-[a-z0-9-]+)?$/.test(stack ?? '')) {
    throw new Error('Supply --profile, --region, --account (12 digits), and --stack timekeeper-sync-dev or timekeeper-sync-prod.');
  }
}

export function assertOwnedStack(stack) {
  if(stack && !stack.Tags?.some(t=>t.Key==='Application' && t.Value==='timekeeper-sync')) throw new Error('Refusing to modify an existing stack without Timekeeper ownership tags.');
}

function run(command,args) {
  const result=spawnSync(command,args,{cwd:root,encoding:'utf8',maxBuffer:16*1024*1024,env:{...process.env,AWS_PAGER:''}});
  if(result.error || result.status!==0) throw new Error(`${command} ${args[0]} failed. Check the tool installation and target credentials; no automatic retry was performed.`);
  return result.stdout;
}

function aws(target,args) {
  return run('aws',[...args,'--profile',target.profile,'--region',target.region,'--output','json']);
}

function existingStack(target,name) {
  const result=spawnSync('aws',['cloudformation','describe-stacks','--stack-name',name,'--profile',target.profile,'--region',target.region,'--output','json'],{cwd:root,encoding:'utf8',env:{...process.env,AWS_PAGER:''}});
  if(result.status===0) return JSON.parse(result.stdout).Stacks[0];
  if(!result.error && /Stack with id .* does not exist/.test(result.stderr ?? '')) return null;
  throw new Error('Could not verify the existing stack. Refusing to deploy.');
}

async function main() {
  const [mode,...flags]=process.argv.slice(2);
  if(!['plan','apply'].includes(mode) || flags.length%2) throw new Error('Use plan or apply followed by --profile, --region, --account and --stack.');
  const target={};
  for(let i=0;i<flags.length;i+=2) {
    const key=flags[i].replace(/^--/,'');
    if(!['profile','region','account','stack'].includes(key) || target[key]) throw new Error('Invalid or duplicate deployment argument.');
    target[key]=flags[i+1];
  }
  validateTarget(target);
  const identity=JSON.parse(aws(target,['sts','get-caller-identity']));
  if(identity.Account!==target.account) throw new Error('AWS account mismatch. No deployment was attempted.');
  const artifactsStack=`${target.stack}-artifacts`;
  assertOwnedStack(existingStack(target,artifactsStack));
  assertOwnedStack(existingStack(target,target.stack));
  if(mode==='plan') {
    console.log(JSON.stringify({verifiedAccount:identity.Account,region:target.region,stacks:[artifactsStack,target.stack],changes:['private artifact bucket','Cognito pool and public client','encrypted DynamoDB table','Rust Lambda Function URL'],note:'Read-only preflight. No resources changed.'},null,2));
    return;
  }
  // Build before the first AWS write. Cargo Lambda supplies the Linux ARM64 toolchain.
  run('cargo',['lambda','build','--release','--arm64','--output-format','zip','--locked']);
  const metadata=JSON.parse(run('cargo',['metadata','--format-version','1','--no-deps']));
  const zip=resolve(metadata.target_directory,'lambda','timekeeper-cloud','bootstrap.zip');
  const digest=createHash('sha256').update(readFileSync(zip)).digest('hex');
  const key=`lambda/${digest}.zip`;
  aws(target,['cloudformation','deploy','--template-file',resolve(root,'infra/artifacts.json'),'--stack-name',artifactsStack,'--tags','Application=timekeeper-sync','--no-fail-on-empty-changeset']);
  const outputs=JSON.parse(aws(target,['cloudformation','describe-stacks','--stack-name',artifactsStack])).Stacks[0].Outputs;
  const bucket=outputs.find(o=>o.OutputKey==='ArtifactBucket')?.OutputValue;
  if(!bucket) throw new Error('Artifact bucket output missing. Stop and inspect the retained stack.');
  aws(target,['s3api','head-bucket','--bucket',bucket,'--expected-bucket-owner',target.account]);
  aws(target,['s3api','put-object','--bucket',bucket,'--key',key,'--body',zip,'--expected-bucket-owner',target.account,'--server-side-encryption','AES256']);
  aws(target,['cloudformation','deploy','--template-file',resolve(root,'infra/template.json'),'--stack-name',target.stack,'--capabilities','CAPABILITY_IAM','--parameter-overrides',`ArtifactBucket=${bucket}`,`ArtifactKey=${key}`,'--tags','Application=timekeeper-sync','--no-fail-on-empty-changeset']);
  const stack=JSON.parse(aws(target,['cloudformation','describe-stacks','--stack-name',target.stack])).Stacks[0];
  console.log(JSON.stringify({status:stack.StackStatus,outputs:stack.Outputs},null,2));
}

if(process.argv[1] && import.meta.url===pathToFileURL(resolve(process.argv[1])).href) {
  main().catch(error=>{console.error(error.message);process.exitCode=1;});
}
