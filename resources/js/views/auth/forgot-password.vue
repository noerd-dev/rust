<script setup lang="ts">
import { computed } from 'vue'
import { Link } from '@inertiajs/vue3'
import { useScreen } from '../../composables/useScreen'
import { __ } from '../../runtime/i18n'
import AuthShell from '../../components/auth/AuthShell.vue'
import AuthInput from '../../components/auth/AuthInput.vue'
import Button from '../../components/ui/Button.vue'

const screen = useScreen()
const props = computed(() => screen.props.value)
</script>

<template>
    <AuthShell :title="props.title" :description="props.description" :status="props.status">
        <form class="space-y-6" @submit.prevent="screen.call('sendPasswordResetLink')">
            <AuthInput name="email" type="email" :label="__('Email address')" />

            <div>
                <Button type="submit" class="w-full justify-center">
                    {{ __('Email password reset link') }}
                </Button>
            </div>
        </form>

        <p class="mt-10 text-center text-sm/6 text-gray-500">
            <Link :href="props.loginUrl" class="font-semibold">
                {{ __('Back to login') }}
            </Link>
        </p>
    </AuthShell>
</template>
