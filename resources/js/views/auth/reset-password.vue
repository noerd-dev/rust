<script setup lang="ts">
import { useScreen } from '../../composables/useScreen'
import { __ } from '../../runtime/i18n'
import AuthShell from '../../components/auth/AuthShell.vue'
import AuthInput from '../../components/auth/AuthInput.vue'
import Button from '../../components/ui/Button.vue'

const screen = useScreen()
</script>

<template>
    <AuthShell :title="screen.props.value.title" :description="screen.props.value.description" :status="screen.props.value.status">
        <form class="space-y-6" @submit.prevent="screen.call('resetPassword')">
            <AuthInput name="email" type="email" :label="__('Email address')" />
            <AuthInput name="password" type="password" :label="__('Password')" />
            <AuthInput name="password_confirmation" type="password" :label="__('Confirm password')" />

            <div>
                <Button type="submit" class="w-full justify-center">
                    {{ __('Reset password') }}
                </Button>
            </div>
        </form>
    </AuthShell>
</template>
