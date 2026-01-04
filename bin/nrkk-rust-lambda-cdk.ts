#!/usr/bin/env node
import 'source-map-support/register';
import * as cdk from 'aws-cdk-lib';
import { NrkkRustLambdaStack } from '../lib/nrkk-rust-lambda-stack';

const app = new cdk.App();
new NrkkRustLambdaStack(app, 'NrkkRustLambdaStack', {
  env: {
    account: process.env.CDK_DEFAULT_ACCOUNT,
    region: process.env.CDK_DEFAULT_REGION,
  },
});